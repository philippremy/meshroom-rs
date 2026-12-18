# Loaded by every CMake project in the superbuild, through the CMAKE_TOOLCHAIN_FILE
# environment variable. Keeps them from picking up libraries installed on this machine.
set(CMAKE_FIND_USE_PACKAGE_REGISTRY OFF)
set(CMAKE_FIND_USE_SYSTEM_PACKAGE_REGISTRY OFF)
set(CMAKE_IGNORE_PREFIX_PATH /usr/local /opt/homebrew /opt/local /opt/X11)
# Third-party frameworks (Mono, GStreamer, ...) carry their own image library headers.
# Framework searches honour CMAKE_IGNORE_PATH only for the frameworks directory itself.
# Apple's frameworks come from the SDK and are not affected.
set(CMAKE_IGNORE_PATH
    /Library/Frameworks
    /opt/X11/include
    /opt/X11/lib)
