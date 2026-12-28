#!/bin/bash
set -e
targets=(\
  "aarch64-unknown-linux-gnu" \
  "arm-unknown-linux-gnueabi" \
  "armv5te-unknown-linux-gnueabi" \
  "armv7-unknown-linux-gnueabi" \
  "i686-unknown-linux-gnu" \
  "x86_64-unknown-linux-gnu" \

  #mingw
  "i686-pc-windows-gnu" \
  
  #this fucking crashed and ate up all the ram compiling 
  "x86_64-pc-windows-gnu" \ 
  
  #x86_64-unknown-freebsd
)

for target in "${targets[@]}"; do
  echo testing target "$target"
  cross test --target $target -p ip7z
done 
