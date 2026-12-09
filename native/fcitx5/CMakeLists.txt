cmake_minimum_required(VERSION 3.16)
project(fcitx5-tabwise VERSION 0.3.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)  # fcitx5 5.1.x headers use std::span, std::ranges and std::source_location
set(CMAKE_CXX_STANDARD_REQUIRED ON)
if(NOT CMAKE_BUILD_TYPE)
  set(CMAKE_BUILD_TYPE Release)
endif()

find_package(Fcitx5Core REQUIRED)
find_package(Fcitx5Utils REQUIRED)

add_library(tabwise MODULE tabwise.cpp)
target_link_libraries(tabwise PRIVATE Fcitx5::Core Fcitx5::Utils)
set_target_properties(tabwise PROPERTIES PREFIX "lib")

# Where fcitx5 looks for addons (/usr/lib/fcitx5 and /usr/share/fcitx5/addon on Arch).
include(GNUInstallDirs)
set(TABWISE_ADDON_LIBDIR "${CMAKE_INSTALL_FULL_LIBDIR}/fcitx5" CACHE PATH "fcitx5 addon library dir")
set(TABWISE_ADDON_CONFDIR "${CMAKE_INSTALL_FULL_DATADIR}/fcitx5/addon" CACHE PATH "fcitx5 addon config dir")

install(TARGETS tabwise DESTINATION "${TABWISE_ADDON_LIBDIR}")
install(FILES tabwise.conf DESTINATION "${TABWISE_ADDON_CONFDIR}")
