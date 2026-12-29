cmake_minimum_required(VERSION 3.21)

project(mark-installer-ui
    VERSION 0.0.3
    LANGUAGES CXX
)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_AUTOMOC ON)
set(CMAKE_POSITION_INDEPENDENT_CODE ON)

include(CTest)

find_package(Qt6 REQUIRED COMPONENTS
    Core
    Gui
    Qml
    Quick
    QuickControls2
)

qt_standard_project_setup(REQUIRES 6.5)

set(MARK_INSTALLER_CORE_SOURCES
    src/SystemCatalog.h
    src/SystemCatalog.cpp
    src/InstallerController.h
    src/InstallerController.cpp
)

qt_add_library(mark_installer_core STATIC
    ${MARK_INSTALLER_CORE_SOURCES}
)

target_include_directories(mark_installer_core PUBLIC
    ${CMAKE_CURRENT_SOURCE_DIR}/src
)

target_link_libraries(mark_installer_core PUBLIC
    Qt6::Core
    Qt6::Gui
    Qt6::Qml
    Qt6::Quick
    Qt6::QuickControls2
)

set_source_files_properties(
    src/SystemCatalog.cpp
    src/InstallerController.cpp
    PROPERTIES COMPILE_OPTIONS "-Wall;-Wextra"
)

set_source_files_properties(qml/Theme.qml PROPERTIES
    QT_QML_SINGLETON_TYPE TRUE
    QT_RESOURCE_ALIAS Theme.qml
)
set_source_files_properties(qml/Main.qml PROPERTIES
    QT_RESOURCE_ALIAS Main.qml
)
set_source_files_properties(qml/components/LeosBadge.qml PROPERTIES
    QT_RESOURCE_ALIAS LeosBadge.qml
)
set_source_files_properties(qml/components/LeosButton.qml PROPERTIES
    QT_RESOURCE_ALIAS LeosButton.qml
)
set_source_files_properties(qml/components/LeosCard.qml PROPERTIES
    QT_RESOURCE_ALIAS LeosCard.qml
)
set_source_files_properties(qml/components/LeosTextField.qml PROPERTIES
    QT_RESOURCE_ALIAS LeosTextField.qml
)
set_source_files_properties(qml/components/StepHeader.qml PROPERTIES
    QT_RESOURCE_ALIAS StepHeader.qml
)
set_source_files_properties(qml/components/ValidationBanner.qml PROPERTIES
    QT_RESOURCE_ALIAS ValidationBanner.qml
)
set_source_files_properties(qml/steps/WelcomeStep.qml PROPERTIES
    QT_RESOURCE_ALIAS WelcomeStep.qml
)
set_source_files_properties(qml/steps/RegionStep.qml PROPERTIES
    QT_RESOURCE_ALIAS RegionStep.qml
)
set_source_files_properties(qml/steps/TimezoneStep.qml PROPERTIES
    QT_RESOURCE_ALIAS TimezoneStep.qml
)
set_source_files_properties(qml/steps/KeyboardStep.qml PROPERTIES
    QT_RESOURCE_ALIAS KeyboardStep.qml
)
set_source_files_properties(qml/steps/IdentityStep.qml PROPERTIES
    QT_RESOURCE_ALIAS IdentityStep.qml
)
set_source_files_properties(qml/steps/StorageStep.qml PROPERTIES
    QT_RESOURCE_ALIAS StorageStep.qml
)
set_source_files_properties(qml/steps/ReviewStep.qml PROPERTIES
    QT_RESOURCE_ALIAS ReviewStep.qml
)
set_source_files_properties(qml/steps/InstallProgressStep.qml PROPERTIES
    QT_RESOURCE_ALIAS InstallProgressStep.qml
)

qt_add_qml_module(mark_installer_core
    URI MarkInstaller
    VERSION 1.0
    RESOURCE_PREFIX /qt/qml
    NO_PLUGIN
    QML_FILES
        qml/Theme.qml
        qml/Main.qml
        qml/components/LeosBadge.qml
        qml/components/LeosButton.qml
        qml/components/LeosCard.qml
        qml/components/LeosTextField.qml
        qml/components/StepHeader.qml
        qml/components/ValidationBanner.qml
        qml/steps/WelcomeStep.qml
        qml/steps/RegionStep.qml
        qml/steps/TimezoneStep.qml
        qml/steps/KeyboardStep.qml
        qml/steps/IdentityStep.qml
        qml/steps/StorageStep.qml
        qml/steps/ReviewStep.qml
        qml/steps/InstallProgressStep.qml
)

qt_add_executable(mark-installer-ui
    src/main.cpp
)

target_link_libraries(mark-installer-ui PRIVATE
    mark_installer_core
)

target_compile_options(mark-installer-ui PRIVATE -Wall -Wextra)

install(TARGETS mark-installer-ui
    RUNTIME DESTINATION bin
)

if(BUILD_TESTING)
    find_package(Qt6 REQUIRED COMPONENTS Test)

    qt_add_executable(tst_installer_controller
        tests/tst_installer_controller.cpp
    )

    target_link_libraries(tst_installer_controller PRIVATE
        mark_installer_core
        Qt6::Test
    )

    target_compile_options(tst_installer_controller PRIVATE -Wall -Wextra)

    add_test(NAME tst_installer_controller
        COMMAND tst_installer_controller
    )
    set_tests_properties(tst_installer_controller PROPERTIES
        ENVIRONMENT "QT_QPA_PLATFORM=offscreen"
    )
endif()
