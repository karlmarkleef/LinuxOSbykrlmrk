#!/usr/bin/env python3
import json
import sys

with open('/tmp/sfdisk_output.json') as f:
    data = json.load(f)

pt = data['partitiontable']
print('Keys in partition_table:', list(pt.keys()))
print('firstlba:', pt.get('firstlba'))
print('lastlba:', pt.get('lastlba'))
for p in pt.get('partitions', []):
    print('Partition keys:', list(p.keys()))
