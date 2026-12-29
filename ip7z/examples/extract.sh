#!/bin/sh
set -e
cd "$(dirname "$0")"

run() {
    cargo run --release -p ip7z --example "$@"
}

mkdir -p tmp
if [ ! -f tmp/big.bin ]; then
    head -c 500M /dev/urandom > tmp/big.bin
fi

echo "1) extract"
echo "2) compress"
printf "> "
read -r choice

case "$choice" in
    1)
        if [ ! -f tmp/big.7z ]; then
            run compress -- tmp/big.bin tmp/big.7z
        fi
        rm -rf tmp/out
        run extract -- tmp/big.7z tmp/out
        ;;
    2)
        run compress -- tmp/big.bin tmp/big.7z
        ;;
    *)
        echo "enter 1 or 2" >&2
        exit 1
        ;;
esac