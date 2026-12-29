#!/bin/sh
set -x
mkdir -p ./tmp
rm -r ./tmp/out
if [ ! -f ./tmp/big.bin ] ; then
    head -c 500M /dev/urandom > ./tmp/big.bin
fi
if [ ! -f ./tmp/big.7z ] ; then
    7z a ./tmp/big.7z ./tmp/big.bin
fi
cargo run --release -p ip7z --example extract -- ./tmp/big.7z ./tmp/out