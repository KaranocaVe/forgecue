add_executable(test_core_bridge
    test_core_bridge.cpp
)

set_target_properties(test_core_bridge PROPERTIES
    BUILD_RPATH "${FORGECUE_CABI_RESOLVED_LIB_DIR}"
)

target_link_libraries(test_core_bridge
    PRIVATE
        forgecue_kde_core
        Qt6::Test
)

add_test(NAME test_core_bridge COMMAND test_core_bridge)
