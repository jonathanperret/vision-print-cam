#!/bin/sh
# usage: dis.sh START END [firmware]   (hex addresses, 7 digits) -- prints "addr: instruction" from re/<firmware>.dis
awk -F'\t' -v a="$1" -v b="$2" '{x=$1; gsub(/[ :]/,"",x); if (length(x)==7 && x>=a && x<=b) print x": "$3}' "$(dirname "$0")/../${3:-stock-211646}.dis"
