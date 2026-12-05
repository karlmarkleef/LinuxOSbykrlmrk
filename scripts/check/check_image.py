from PIL import Image
img = Image.open("/mnt/h/LinuxOSbykrlmrk/assets/branding/original/mark-linux-original.jpg")
print(f"Format: {img.format}")
print(f"Size: {img.size}")
print(f"Mode: {img.mode}")
print(f"Info: {img.info}")