#!/usr/bin/env python3
import json

# Simulate what the Rust code does
json_str = '''{
   "partitiontable": {
      "label": "gpt",
      "id": "31FA382A-D595-4B95-8171-0670E47ED97D",
      "device": "/test.img",
      "unit": "sectors",
      "firstlba": 2048,
      "lastlba": 16777182,
      "sectorsize": 512,
      "partitions": [
         {
            "node": "/test.img1",
            "start": 2048,
            "size": 204800,
            "type": "C12A7328-F81F-11D2-BA4B-00A0C93EC93B",
            "uuid": "742B38A4-ED3C-42B9-A467-1E9B26EB62A1",
            "name": "MARK-EFI"
         }
      ]
   }
}'''

data = json.loads(json_str)
pt = data['partitiontable']
print("label:", pt['label'])
print("id:", pt['id'])
print("firstlba:", pt['firstlba'])
print("lastlba:", pt['lastlba'])
print("sectorsize:", pt.get('sectorsize', 'MISSING'))
for p in pt['partitions']:
    print(f"  node: {p['node']}, start: {p['start']}, size: {p['size']}, type: {p['type']}, uuid: {p.get('uuid', 'MISSING')}, name: {p['name']}")
    print(f"  end: {p.get('end', 'MISSING - will default to 0')}")

print("\nJSON structure is valid!")
