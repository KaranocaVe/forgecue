cmake_minimum_required(VERSION 3.24)

project(forgecue-kde
    VERSION 0.6.5 # x-release-please-version
    DESCRIPTION "ForgeCue native KDE Plasma 6 developer notification hub"
    LANGUAGES CXX
)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_AUTOMOC ON)
set(CMAKE_AUTORCC ON)

find_package(ECM 6.0.0 REQUIRED NO_MODULE)
set(CMAKE_MODULE_PATH ${ECM_MODULE_PATH})

include(KDEInstallDirs)
include(KDECMakeSettings)
include(KDECompilerSettings NO_POLICY_SCOPE)
include(ECMFindQmlModule)
include(CTest)

find_package(Qt6 6.6 REQUIRED COMPONENTS
    Core
    Gui
    Widgets
    Quick
    QuickControls2
    Network
    DBus
    Svg
    Test
)

qt_standard_project_setup(REQUIRES 6.6)
if(COMMAND qt_policy)
    qt_policy(SET QTP0001 NEW)
    qt_policy(SET QTP0004 NEW)
endif()

find_package(KF6 6.0 REQUIRED COMPONENTS
    Kirigami
    I18n
    CoreAddons
    Config
    IconThemes
    ColorScheme
    Notifications
    StatusNotifierItem
    WindowSystem
)

ecm_find_qmlmodule(org.kde.kirigamiaddons.components REQUIRED)
ecm_find_qmlmodule(org.kde.kirigamiaddons.formcard REQUIRED)
ecm_find_qmlmodule(org.kde.kirigamiaddons.delegates REQUIRED)

# Compile-time gate for screenshot demo mock server & runner (OFF by default for production releases)
option(FORGECUE_ENABLE_DEMO_HARNESS "Build screenshot demo mock server & runner" OFF)
set(FORGECUE_DEMO_HARNESS_ENABLED 0)
if(FORGECUE_ENABLE_DEMO_HARNESS)
    set(FORGECUE_DEMO_HARNESS_ENABLED 1)
    message(STATUS "ForgeCue KDE demo harness: ENABLED (DemoMockServer + ScreenshotRunner)")
else()
    message(STATUS "ForgeCue KDE demo harness: DISABLED (production release build)")
endif()

# Locate ForgeCue Rust C ABI library and header
set(FORGECUE_CABI_INCLUDE_DIR
    "${CMAKE_CURRENT_SOURCE_DIR}/../../crates/forgecue-cabi/include"
    CACHE PATH "Directory containing forgecue_cabi.h"
)
set(FORGECUE_CABI_LIB_DIR
    ""
    CACHE PATH "Directory containing libforgecue_cabi.so"
)

set(_cabi_search_hints
    "${FORGECUE_CABI_LIB_DIR}"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../target/release"
    "${CMAKE_CURRENT_SOURCE_DIR}/../../target/debug"
)

find_library(FORGECUE_CABI_LIBRARY
    NAMES forgecue_cabi
    HINTS ${_cabi_search_hints}
    REQUIRED
)

get_filename_component(FORGECUE_CABI_RESOLVED_LIB_DIR "${FORGECUE_CABI_LIBRARY}" DIRECTORY)

message(STATUS "ForgeCue C ABI include: ${FORGECUE_CABI_INCLUDE_DIR}")
message(STATUS "ForgeCue C ABI library: ${FORGECUE_CABI_LIBRARY}")

# Optional Velopack auto-updater for Linux AppImage builds (gracefully disabled for pure-source / distro packages)
option(FORGECUE_ENABLE_VELOPACK "Enable Velopack auto-updater for AppImage builds" ON)
set(VELOPACK_LIBC_DIR
    ""
    CACHE PATH "Path to extracted velopack_libc directory"
)

set(FORGECUE_VELOPACK_ENABLED 0)
set(VELOPACK_LIBC_INCLUDE_DIR "")
set(VELOPACK_LIBC_LIBRARY "")
set(VELOPACK_LIBC_RESOLVED_LIB_DIR "")
set(VELOPACK_LIBC_REALPATH "")
set(VELOPACK_LIBC_FILENAME "")

if(FORGECUE_ENABLE_VELOPACK AND NOT "${VELOPACK_LIBC_DIR}" STREQUAL "")
    set(_vpk_arch "")
    string(TOLOWER "${CMAKE_SYSTEM_PROCESSOR}" _proc_lower)
    if(_proc_lower MATCHES "^(x86_64|amd64)$")
        set(_vpk_arch "x64")
    elseif(_proc_lower MATCHES "^(aarch64|arm64)$")
        set(_vpk_arch "arm64")
    endif()

    set(_vpk_header "${VELOPACK_LIBC_DIR}/include/Velopack.hpp")
    set(_vpk_candidates "")
    if(NOT "${_vpk_arch}" STREQUAL "")
        list(APPEND _vpk_candidates
            "${VELOPACK_LIBC_DIR}/lib/velopack_libc_linux_${_vpk_arch}_gnu.so"
            "${VELOPACK_LIBC_DIR}/velopack_libc_linux_${_vpk_arch}_gnu.so"
            "${VELOPACK_LIBC_DIR}/lib-static/velopack_libc_linux_${_vpk_arch}_gnu.a"
            "${VELOPACK_LIBC_DIR}/lib/velopack_libc_linux_${_vpk_arch}_gnu.a"
            "${VELOPACK_LIBC_DIR}/velopack_libc_linux_${_vpk_arch}_gnu.a"
        )
    endif()

    foreach(_cand IN LISTS _vpk_candidates)
        if(EXISTS "${_cand}")
            set(VELOPACK_LIBC_LIBRARY "${_cand}")
            break()
        endif()
    endforeach()

    if(EXISTS "${_vpk_header}" AND NOT "${VELOPACK_LIBC_LIBRARY}" STREQUAL "")
        set(FORGECUE_VELOPACK_ENABLED 1)
        set(VELOPACK_LIBC_INCLUDE_DIR "${VELOPACK_LIBC_DIR}/include")
        get_filename_component(VELOPACK_LIBC_RESOLVED_LIB_DIR "${VELOPACK_LIBC_LIBRARY}" DIRECTORY)
        get_filename_component(VELOPACK_LIBC_REALPATH "${VELOPACK_LIBC_LIBRARY}" REALPATH)
        get_filename_component(VELOPACK_LIBC_FILENAME "${VELOPACK_LIBC_LIBRARY}" NAME)
        message(STATUS "Velopack enabled — include: ${VELOPACK_LIBC_INCLUDE_DIR}, library: ${VELOPACK_LIBC_LIBRARY}")
    else()
        message(STATUS "Velopack disabled — VELOPACK_LIBC_DIR (${VELOPACK_LIBC_DIR}) missing include/Velopack.hpp or matching Linux library for '${CMAKE_SYSTEM_PROCESSOR}'")
    endif()
else()
    message(STATUS "Velopack disabled — system/source package build")
endif()

# Compile KDE KI18n .po catalogs into the build tree so uninstalled runs and CTest always resolve .mo files
find_program(FORGECUE_MSGFMT msgfmt REQUIRED)

set(FORGECUE_KDE_PO_LOCALES
    zh_CN
    zh_TW
    ja
    ko
    de
    fr
    es
    pt_BR
    ru
    it
    pl
)

set(FORGECUE_KDE_BUILD_LOCALEDIR "${CMAKE_CURRENT_BINARY_DIR}/localedir")
set(_forgecue_kde_build_mo_outputs "")
foreach(_locale IN LISTS FORGECUE_KDE_PO_LOCALES)
    set(_po_file "${CMAKE_CURRENT_SOURCE_DIR}/po/${_locale}/forgecue-kde.po")
    set(_mo_dir "${FORGECUE_KDE_BUILD_LOCALEDIR}/${_locale}/LC_MESSAGES")
    set(_mo_file "${_mo_dir}/forgecue-kde.mo")
    add_custom_command(
        OUTPUT "${_mo_file}"
        COMMAND "${CMAKE_COMMAND}" -E make_directory "${_mo_dir}"
        COMMAND "${FORGECUE_MSGFMT}" -o "${_mo_file}" "${_po_file}"
        DEPENDS "${_po_file}"
        COMMENT "Compiling KDE translation catalog ${_locale}/forgecue-kde.po"
        VERBATIM
    )
    list(APPEND _forgecue_kde_build_mo_outputs "${_mo_file}")
endforeach()

add_custom_target(forgecue_kde_build_mo ALL
    DEPENDS ${_forgecue_kde_build_mo_outputs}
)

# Core + Platform library shared by app executable and QTest targets
add_library(forgecue_kde_core STATIC
    src/core/CabiHelpers.h
    src/core/CoreBridgeHost.h
    src/core/SyncStatusController.h
    src/core/SyncStatusController.cpp
    src/core/AccountOnboardingController.h
    src/core/AccountOnboardingController.cpp
    src/core/ConfigController.h
    src/core/ConfigController.cpp
    src/core/InboxActionsController.h
    src/core/InboxActionsController.cpp
    src/core/CoreBridge.h
    src/core/CoreBridge.cpp
    src/core/CoreBridgeQuery.cpp
    src/core/NotificationListModel.h
    src/core/NotificationListModel.cpp
    src/core/AccountListModel.h
    src/core/AccountListModel.cpp
    src/core/ProviderListModel.h
    src/core/ProviderListModel.cpp
    src/core/ContainerListModel.h
    src/core/ContainerListModel.cpp
    src/platform/TrayController.h
    src/platform/TrayController.cpp
    src/platform/NotificationController.h
    src/platform/NotificationController.cpp
    src/platform/SystemMonitor.h
    src/platform/SystemMonitor.cpp
    src/platform/ThemeController.h
    src/platform/ThemeController.cpp
    src/platform/I18nHelper.h
    src/platform/I18nHelper.cpp
    src/platform/UpdateController.h
    src/platform/UpdateController.cpp
)

if(FORGECUE_ENABLE_DEMO_HARNESS)
    target_sources(forgecue_kde_core
        PRIVATE
            src/demo/DemoMockServer.h
            src/demo/DemoMockServer.cpp
            src/demo/ScreenshotRunner.h
            src/demo/ScreenshotRunner.cpp
    )
    set(_demo_server_bin_dir "${FORGECUE_CABI_LIB_DIR}")
    if("${_demo_server_bin_dir}" STREQUAL "")
        set(_demo_server_bin_dir "${FORGECUE_CABI_RESOLVED_LIB_DIR}")
    endif()
    set_source_files_properties(src/demo/DemoMockServer.cpp
        PROPERTIES
            COMPILE_DEFINITIONS "FORGECUE_DEMO_SERVER_DEFAULT_BIN=\"${_demo_server_bin_dir}/forgecue-demo-server\""
    )
endif()

target_include_directories(forgecue_kde_core
    PUBLIC
        "${CMAKE_CURRENT_SOURCE_DIR}/src"
        "${FORGECUE_CABI_INCLUDE_DIR}"
)

target_link_libraries(forgecue_kde_core
    PUBLIC
        Qt6::Core
        Qt6::Gui
        Qt6::Widgets
        Qt6::Quick
        Qt6::QuickControls2
        Qt6::Network
        Qt6::DBus
        Qt6::Svg
        KF6::Kirigami
        KF6::I18n
        KF6::CoreAddons
        KF6::ConfigCore
        KF6::ConfigGui
        KF6::IconThemes
        KF6::ColorScheme
        KF6::Notifications
        KF6::StatusNotifierItem
        KF6::WindowSystem
        "${FORGECUE_CABI_LIBRARY}"
)

add_dependencies(forgecue_kde_core forgecue_kde_build_mo)

# Scope build-directory, demo-harness, and Velopack definitions strictly to the few source files
# that consume them so all other translation units (including Qt QML AOT .cpp files) share
# identical compiler flags and achieve ~95% ccache hits between distro and Velopack builds.
set_source_files_properties(src/platform/I18nHelper.cpp
    PROPERTIES
        COMPILE_DEFINITIONS "FORGECUE_KDE_BUILD_LOCALEDIR=\"${FORGECUE_KDE_BUILD_LOCALEDIR}\""
)

set(_velopack_sources
    src/platform/UpdateController.cpp
    src/main.cpp
)
set_source_files_properties(${_velopack_sources}
    PROPERTIES
        COMPILE_DEFINITIONS "FORGECUE_ENABLE_VELOPACK=${FORGECUE_VELOPACK_ENABLED}"
)

set_source_files_properties(src/main.cpp
    APPEND
    PROPERTIES
        COMPILE_DEFINITIONS "FORGECUE_ENABLE_DEMO_HARNESS=${FORGECUE_DEMO_HARNESS_ENABLED}"
)

if(FORGECUE_VELOPACK_ENABLED)
    # Velopack.hpp throws std::runtime_error on FFI failures; KDECompilerSettings disables
    # exceptions by default, so re-enable them strictly for the two files consuming Velopack.hpp.
    set_source_files_properties(${_velopack_sources}
        PROPERTIES
            COMPILE_OPTIONS "-fexceptions;-isystem;${VELOPACK_LIBC_INCLUDE_DIR}"
    )
    if("${VELOPACK_LIBC_FILENAME}" MATCHES "\\.so(\\.[0-9]+)*$")
        # Official velopack_libc_linux_*_gnu.so has no DT_SONAME; link via -L/-l:filename
        # so DT_NEEDED stores only the bare filename and resolves via $ORIGIN/../lib.
        target_link_directories(forgecue_kde_core
            PUBLIC
                "${VELOPACK_LIBC_RESOLVED_LIB_DIR}"
        )
        target_link_libraries(forgecue_kde_core
            PUBLIC
                "-l:${VELOPACK_LIBC_FILENAME}"
        )
    else()
        target_link_libraries(forgecue_kde_core
            PUBLIC
                "${VELOPACK_LIBC_LIBRARY}"
        )
    endif()
endif()

target_compile_options(forgecue_kde_core
    PRIVATE
        -Wall
        -Wextra
        -Wpedantic
)

# Main KDE Plasma 6 application
add_executable(forgecue-kde
    src/main.cpp
)

target_compile_definitions(forgecue-kde
    PRIVATE
        FORGECUE_KDE_VERSION="${PROJECT_VERSION}"
)

set(_forgecue_build_rpath "${FORGECUE_CABI_RESOLVED_LIB_DIR}")
if(FORGECUE_VELOPACK_ENABLED AND NOT "${VELOPACK_LIBC_RESOLVED_LIB_DIR}" STREQUAL "")
    list(APPEND _forgecue_build_rpath "${VELOPACK_LIBC_RESOLVED_LIB_DIR}")
endif()

set(_forgecue_install_rpath "\$ORIGIN/../lib")
if(NOT "${KDE_INSTALL_LIBDIR}" STREQUAL "lib")
    list(APPEND _forgecue_install_rpath "\$ORIGIN/../${KDE_INSTALL_LIBDIR}")
endif()
list(APPEND _forgecue_install_rpath "${CMAKE_INSTALL_FULL_LIBDIR}")

set_target_properties(forgecue-kde PROPERTIES
    BUILD_RPATH "${_forgecue_build_rpath}"
    INSTALL_RPATH "${_forgecue_install_rpath}"
    INSTALL_RPATH_USE_LINK_PATH FALSE
)

qt_add_qml_module(forgecue-kde
    URI io.forgecue.kde
    VERSION 1.0
    QML_FILES
        qml/Main.qml
        qml/NotificationListPage.qml
        qml/NotificationDetailPage.qml
        qml/SettingsDialog.qml
        qml/AddAccountDialog.qml
        qml/components/ProviderIcon.qml
        qml/components/SidebarContent.qml
        qml/components/ThemePreviewPicker.qml
        qml/components/BreezeSegmentedControl.qml
        qml/components/FlatLabelTag.qml
        qml/components/NotificationRowDelegate.qml
        qml/components/StatusBar.qml
        qml/components/ShortcutsDialog.qml
        qml/settings/SettingsGeneralPage.qml
        qml/settings/SettingsNotificationsPage.qml
        qml/settings/SettingsFiltersPage.qml
        qml/settings/SettingsAccountsPage.qml
        qml/settings/SettingsAdvancedPage.qml
        qml/detail/DetailActionsBar.qml
        qml/detail/DetailHeader.qml
        qml/detail/DetailChecksSection.qml
        qml/detail/DetailReviewersSection.qml
        qml/detail/DetailLabelsSection.qml
        qml/detail/DetailIssueFieldsSection.qml
        qml/detail/DetailMetadataSection.qml
    RESOURCES
        data/icons/hicolor/scalable/apps/org.forgecue.kde.svg
        data/icons/providers/github.svg
        data/icons/providers/gitlab.svg
        data/icons/providers/gitea.svg
        data/icons/providers/bitbucket.svg
        data/icons/providers/bitbucket_dc.svg
        data/icons/providers/gitee.svg
        data/icons/providers/gitcode.svg
        data/icons/providers/huggingface.svg
        data/icons/providers/gerrit.svg
        data/icons/providers/linear.svg
        data/icons/providers/discourse.svg
        data/icons/providers/sentry.svg
        data/icons/providers/gotify.svg
        data/icons/providers/ntfy.svg
        data/icons/providers/feed.svg
)

target_link_libraries(forgecue-kde
    PRIVATE
        forgecue_kde_core
)

# Desktop integration installs
install(TARGETS forgecue-kde ${KDE_INSTALL_TARGETS_DEFAULT_ARGS})

get_filename_component(FORGECUE_CABI_REALPATH "${FORGECUE_CABI_LIBRARY}" REALPATH)
get_filename_component(FORGECUE_CABI_FILENAME "${FORGECUE_CABI_LIBRARY}" NAME)
if("${FORGECUE_CABI_FILENAME}" MATCHES "\\.so(\\.[0-9]+)*$")
    install(FILES "${FORGECUE_CABI_REALPATH}"
        DESTINATION "${KDE_INSTALL_LIBDIR}"
        RENAME "${FORGECUE_CABI_FILENAME}"
        PERMISSIONS
            OWNER_READ OWNER_WRITE OWNER_EXECUTE
            GROUP_READ GROUP_EXECUTE
            WORLD_READ WORLD_EXECUTE
    )
endif()

if(FORGECUE_VELOPACK_ENABLED AND "${VELOPACK_LIBC_FILENAME}" MATCHES "\\.so(\\.[0-9]+)*$")
    install(FILES "${VELOPACK_LIBC_REALPATH}"
        DESTINATION "${KDE_INSTALL_LIBDIR}"
        RENAME "${VELOPACK_LIBC_FILENAME}"
        PERMISSIONS
            OWNER_READ OWNER_WRITE OWNER_EXECUTE
            GROUP_READ GROUP_EXECUTE
            WORLD_READ WORLD_EXECUTE
    )
endif()

install(FILES data/org.forgecue.kde.desktop DESTINATION ${KDE_INSTALL_APPDIR})
install(FILES data/org.forgecue.kde.metainfo.xml DESTINATION ${KDE_INSTALL_METAINFODIR})
install(FILES data/forgecue.notifyrc DESTINATION ${KDE_INSTALL_KNOTIFYRCDIR})
install(FILES data/icons/hicolor/scalable/apps/org.forgecue.kde.svg
    DESTINATION ${KDE_INSTALL_ICONDIR}/hicolor/scalable/apps
)

ki18n_install(po)

if(BUILD_TESTING)
    add_subdirectory(tests)
    find_program(FORGECUE_APPSTREAMCLI appstreamcli)
    if(FORGECUE_APPSTREAMCLI)
        add_test(
            NAME validate_metainfo
            COMMAND "${FORGECUE_APPSTREAMCLI}" validate --no-net "${CMAKE_CURRENT_SOURCE_DIR}/data/org.forgecue.kde.metainfo.xml"
        )
    endif()
endif()
