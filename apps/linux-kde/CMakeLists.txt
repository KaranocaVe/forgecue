cmake_minimum_required(VERSION 3.24)

project(forgecue-kde
    VERSION 0.5.1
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
ecm_find_qmlmodule(org.kde.kirigamiaddons.settings REQUIRED)
ecm_find_qmlmodule(org.kde.kirigamiaddons.delegates REQUIRED)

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

# Core + Platform + Demo library shared by app executable and QTest targets
add_library(forgecue_kde_core STATIC
    src/core/CabiHelpers.h
    src/core/CoreBridge.h
    src/core/CoreBridge.cpp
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
    src/demo/DemoMockServer.h
    src/demo/DemoMockServer.cpp
    src/demo/ScreenshotRunner.h
    src/demo/ScreenshotRunner.cpp
)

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

set(_forgecue_install_rpath "\$ORIGIN/../lib")
if(NOT "${KDE_INSTALL_LIBDIR}" STREQUAL "lib")
    list(APPEND _forgecue_install_rpath "\$ORIGIN/../${KDE_INSTALL_LIBDIR}")
endif()
list(APPEND _forgecue_install_rpath "${CMAKE_INSTALL_FULL_LIBDIR}")

set_target_properties(forgecue-kde PROPERTIES
    BUILD_RPATH "${FORGECUE_CABI_RESOLVED_LIB_DIR}"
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

install(FILES data/org.forgecue.kde.desktop DESTINATION ${KDE_INSTALL_APPDIR})
install(FILES data/org.forgecue.kde.metainfo.xml DESTINATION ${KDE_INSTALL_METAINFODIR})
install(FILES data/forgecue.notifyrc DESTINATION ${KDE_INSTALL_KNOTIFYRCDIR})
install(FILES data/icons/hicolor/scalable/apps/org.forgecue.kde.svg
    DESTINATION ${KDE_INSTALL_ICONDIR}/hicolor/scalable/apps
)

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
