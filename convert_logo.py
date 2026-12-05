#!/usr/bin/env python3
"""
Convert Mark Linux logo to ASCII art for Fastfetch
"""
from PIL import Image
import sys

def image_to_ascii(image_path, output_path, max_width=60, use_color=True):
    """Convert image to ASCII art"""
    img = Image.open(image_path)
    
    # Resize maintaining aspect ratio
    aspect_ratio = img.height / img.width
    new_height = int(max_width * aspect_ratio * 0.5)  # 0.5 for character aspect ratio
    img = img.resize((max_width, new_height), Image.Resampling.LANCZOS)
    
    # Convert to grayscale
    img = img.convert('L')
    
    # ASCII characters from dark to light
    ascii_chars = "@%#*+=-:. "
    
    # Convert to ASCII
    ascii_art = []
    for y in range(img.height):
        line = ""
        for x in range(img.width):
            pixel = img.getpixel((x, y))
            # Invert so darker = more dense character
            idx = int((255 - pixel) / 255 * (len(ascii_chars) - 1))
            line += ascii_chars[idx]
        ascii_art.append(line)
    
    # Write to file
    with open(output_path, 'w') as f:
        f.write('\n'.join(ascii_art))
    
    print(f"ASCII art saved to {output_path}")
    print(f"Dimensions: {max_width}x{new_height}")

def image_to_color_ascii(image_path, output_path, max_width=60):
    """Convert image to colored ANSI ASCII art"""
    img = Image.open(image_path)
    
    # Resize maintaining aspect ratio
    aspect_ratio = img.height / img.width
    new_height = int(max_width * aspect_ratio * 0.5)
    img = img.resize((max_width, new_height), Image.Resampling.LANCZOS)
    
    # Convert to RGB
    img = img.convert('RGB')
    
    ascii_chars = "█▓▒░ "
    
    ascii_art = []
    for y in range(img.height):
        line = ""
        for x in range(img.width):
            r, g, b = img.getpixel((x, y))
            # Convert to grayscale for character selection
            gray = int(0.299 * r + 0.587 * g + 0.114 * b)
            idx = int((255 - gray) / 255 * (len(ascii_chars) - 1))
            char = ascii_chars[idx]
            # ANSI color
            line += f"\033[38;2;{r};{g};{b}m{char}\033[0m"
        ascii_art.append(line)
    
    with open(output_path, 'w') as f:
        f.write('\n'.join(ascii_art))
    
    print(f"Colored ASCII art saved to {output_path}")

if __name__ == "__main__":
    input_path = "/mnt/h/LinuxOSbykrlmrk/assets/branding/original/mark-linux-original.jpg"
    
    # Create output directory
    import os
    os.makedirs("/mnt/h/LinuxOSbykrlmrk/assets/branding/fastfetch", exist_ok=True)
    
    # Generate monochrome ASCII
    image_to_ascii(
        "/mnt/h/LinuxOSbykrlmrk/assets/branding/original/mark-linux-original.jpg",
        "/mnt/h/LinuxOSbykrlmrk/assets/branding/fastfetch/mark-linux.txt",
        max_width=50
    )
    
    # Generate colored ASCII
    try:
        from PIL import Image
        img = Image.open("/mnt/h/LinuxOSbykrlmrk/assets/branding/original/mark-linux-original.jpg")
        aspect_ratio = img.height / img.width
        max_width = 50
        new_height = int(50 * (img.height / img.width) * 0.5)
        img = img.resize((50, int(50 * aspect_ratio * 0.5)), Image.Resampling.LANCZOS)
        img = img.convert('RGB')
        
        ascii_chars = "█▓▒░ "
        ascii_art = []
        for y in range(img.height):
            line = ""
            for x in range(img.width):
                r, g, b = img.getpixel((x, y))
                gray = int(0.299 * r + 0.587 * g + 0.114 * b)
                idx = int((255 - gray) / 255 * 4)
                char = " ▓▒░ "[idx] if idx < 5 else " "
                line += f"\033[38;2;{r};{g};{b}m{char}\033[0m"
            ascii_art.append(line)
        
        with open("/mnt/h/LinuxOSbykrlmrk/assets/branding/fastfetch/mark-linux-color.txt", 'w') as f:
            f.write('\n'.join(ascii_art))
        print("Colored ASCII saved")
    except Exception as e:
        print(f"Color version failed: {e}")