#!/bin/bash
echo "=== ldd /bin/sh ==="
ldd /bin/sh 2>&1
echo ""
echo "=== readelf -d /bin/sh | grep NEEDED ==="
readelf -d /bin/sh 2>&1 | grep NEEDED
echo ""
echo "=== readelf -l /bin/sh | grep INTERP ==="
readelf -l /bin/sh 2>&1 | grep -i interp
echo ""
echo "=== Host libc.so.6 dependencies ==="
ldd /lib/x86_64-linux-gnu/libc.so.6 2>&1
echo ""
echo "=== Host ld-linux dependencies ==="
ldd /lib/x86_64-linux-gnu/ld-linux-x86-64.so.2 2>&1
