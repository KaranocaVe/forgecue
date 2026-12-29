add_executable(test_core_bridge
    test_core_bridge.cpp
)

set_target_properties(test_core_bridge PROPERTIES
    BUILD_RPATH "${_forgecue_build_rpath}"
)

target_compile_definitions(test_core_bridge
    PRIVATE
        FORGECUE_ENABLE_DEMO_HARNESS=${FORGECUE_DEMO_HARNESS_ENABLED}
        FORGECUE_KDE_QML_DIR="${CMAKE_SOURCE_DIR}/qml"
)

target_link_libraries(test_core_bridge
    PRIVATE
        forgecue_kde_core
        Qt6::Test
)

add_test(NAME test_core_bridge COMMAND test_core_bridge)
