#!/bin/zsh
# The linker for Windows programs built on a Mac: `zig cc` brings Windows' libraries with it.
args=()
for a in "$@"; do
  case $a in
    # zig brings these itself, or its linker does not know them
    -lgcc|-lgcc_eh|-lgcc_s|-lmsvcrt|-lmingwex|-lmingw32|-l:libpthread.a|-Wl,--disable-auto-image-base|-Wl,--dynamicbase) ;;
    --target=*) ;;
    # by its full path: zig looks for it under another name
    -lwindows.*) args+=(${HOME}/.cargo/registry/src/*/windows_x86_64_gnullvm-*/lib/lib${a#-l}.a([1]));;
    -Wl,-Bdynamic|-Wl,-Bstatic) ;;
    *) args+=("$a");;
  esac
done
exec zig cc -target x86_64-windows-gnu "${args[@]}" "$SCRIPTAI_MATH"
