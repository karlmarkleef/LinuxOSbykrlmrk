import tomllib
with open('/mnt/h/LinuxOSbykrlmrk/Cargo.toml', 'rb') as f:
    data = tomllib.load(f)
print('Members:', data.get('workspace', {}).get('members', []))
