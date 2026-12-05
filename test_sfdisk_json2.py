#!/usr/bin/env python3
import json
import sys

# Read the sfdisk output
with open('/tmp/sfdisk_output.json') as f:
    data = json.load(f)

pt = data['partitiontable']

# Simulate the Rust struct deserialization
# Check required fields
required_table_fields = ['label', 'id', 'firstlba', 'lastlba', 'sectors', 'partitions']
for f in required_table_fields:
    if f not in pt:
        print(f"MISSING table field: {f}")
        sys.exit(1)
    print(f"  table.{f} = {pt[f]}")

# Check partition fields
required_part_fields = ['node', 'start', 'size', 'type', 'uuid', 'name']
for i, p in enumerate(pt['partitions']):
    print(f"\nPartition {i}:")
    for f in required_part_fields:
        if f not in p:
            print(f"  MISSING partition field: {f}")
        else:
            print(f"  {f} = {p[f]}")
    if 'end' not in p:
        print("  end = (missing, will default to 0)")

print("\nJSON parsing looks OK!")
