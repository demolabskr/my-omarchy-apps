cmake_minimum_required(VERSION 3.21)
project(interval LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)
set(CMAKE_AUTORCC ON)
if(NOT CMAKE_BUILD_TYPE)
  set(CMAKE_BUILD_TYPE Release)
endif()

find_package(Qt6 REQUIRED COMPONENTS Core Gui Network Qml Quick QuickControls2 DBus Widgets Test)
find_package(LayerShellQt REQUIRED)
find_package(PkgConfig REQUIRED)
pkg_check_modules(Wayland REQUIRED IMPORTED_TARGET wayland-client)
find_program(WAYLAND_SCANNER wayland-scanner REQUIRED)

# Everything but main.cpp, shared by the app and the tests, so each source
# compiles once and a new file in src/ needs no line here.
file(GLOB interval_sources CONFIGURE_DEPENDS src/*.cpp src/*.h)
list(REMOVE_ITEM interval_sources ${CMAKE_SOURCE_DIR}/src/main.cpp)
set(lock_protocol ${CMAKE_CURRENT_SOURCE_DIR}/protocols/hyprland-lock-notify-v1.xml)
set(lock_header ${CMAKE_CURRENT_BINARY_DIR}/hyprland-lock-notify-client.h)
set(lock_source ${CMAKE_CURRENT_BINARY_DIR}/hyprland-lock-notify.c)
add_custom_command(OUTPUT ${lock_header} ${lock_source}
  COMMAND ${WAYLAND_SCANNER} client-header ${lock_protocol} ${lock_header}
  COMMAND ${WAYLAND_SCANNER} private-code ${lock_protocol} ${lock_source}
  DEPENDS ${lock_protocol} VERBATIM)
add_library(interval_core STATIC ${interval_sources} ${lock_header} ${lock_source})
target_include_directories(interval_core PUBLIC src ${CMAKE_CURRENT_BINARY_DIR})
target_link_libraries(interval_core PUBLIC
  Qt6::Core Qt6::Gui Qt6::Network Qt6::Qml Qt6::Quick Qt6::QuickControls2 Qt6::DBus Qt6::Widgets LayerShellQt::Interface PkgConfig::Wayland)
target_compile_options(interval_core PUBLIC -Wall -Wextra)

add_executable(interval src/main.cpp src/resources.qrc)
target_link_libraries(interval PRIVATE interval_core)

# The tests load the real Main.qml, so they carry the resources too.
enable_testing()
add_executable(interval_tests tests/interval_tests.cpp src/resources.qrc)
target_link_libraries(interval_tests PRIVATE interval_core Qt6::Test)
add_test(NAME interval_tests COMMAND interval_tests)
add_executable(portable_tests tests/portable-tests.cpp)
add_test(NAME portable_tests COMMAND portable_tests)
set_tests_properties(interval_tests PROPERTIES ENVIRONMENT QT_QPA_PLATFORM=offscreen)

# `cmake --install build --prefix ~/.local` puts the app in the launcher
# before it is packaged; a package installs the same files under /usr.
include(GNUInstallDirs)
install(TARGETS interval RUNTIME DESTINATION ${CMAKE_INSTALL_BINDIR})
install(FILES share/interval.desktop DESTINATION ${CMAKE_INSTALL_DATADIR}/applications)
install(FILES share/interval.svg DESTINATION ${CMAKE_INSTALL_DATADIR}/icons/hicolor/scalable/apps)
install(FILES LICENSE assets/SB_Aggro_Font_license.pdf DESTINATION ${CMAKE_INSTALL_DATADIR}/licenses/interval)
