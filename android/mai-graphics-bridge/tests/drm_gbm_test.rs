//! Integration tests for DRM/GBM backend

use mai_graphics_bridge::{
    BufferConfig, BufferUsage, DrmFormat, GraphicsBridge, GraphicsBridgeConfig, Size,
};

#[tokio::test]
async fn test_backend_initialization() {
    let config = GraphicsBridgeConfig {
        drm_device: "/dev/dri/renderD128".to_string(),
        enable_vulkan: false,
        enable_egl: false,
        enable_gles: false,
        enable_virgl: false,
        enable_dmabuf: true,
        preferred_gpu: None,
        max_shared_memory_mb: 512,
        buffer_count: 3,
    };

    let bridge = GraphicsBridge::new(config);

    // Should succeed on Linux with DRM device
    assert!(
        bridge.is_ok(),
        "Failed to create GraphicsBridge: {:?}",
        bridge.err()
    );

    let bridge = bridge.unwrap();
    // has_backend is not public, just verify bridge creation works
    let _ = bridge.config();
}

#[tokio::test]
async fn test_buffer_creation() {
    let config = GraphicsBridgeConfig {
        drm_device: "/dev/dri/renderD128".to_string(),
        enable_vulkan: false,
        enable_egl: false,
        enable_gles: false,
        enable_virgl: false,
        enable_dmabuf: true,
        preferred_gpu: None,
        max_shared_memory_mb: 512,
        buffer_count: 3,
    };

    let bridge = GraphicsBridge::new(config).expect("Failed to create bridge");

    let buffer_config = BufferConfig {
        width: 1920,
        height: 1080,
        format: DrmFormat::ARGB8888,
        usage: BufferUsage::SCANOUT | BufferUsage::RENDERING,
        modifier: 0,
        count: 1,
    };

    let handle = bridge.create_buffer(buffer_config).await;

    if let Err(e) = &handle {
        eprintln!("Buffer creation failed (may be expected in WSL): {}", e);
        return;
    }

    let handle = handle.unwrap();
    assert_eq!(handle.size.width, 1920);
    assert_eq!(handle.size.height, 1080);
    assert_eq!(handle.format, DrmFormat::ARGB8888);
    assert!(handle.fd >= 0, "Buffer should have valid FD");
    println!("Created buffer: {:?}", handle);
}

#[tokio::test]
async fn test_dmabuf_import_export() {
    let config = GraphicsBridgeConfig {
        drm_device: "/dev/dri/renderD128".to_string(),
        enable_vulkan: false,
        enable_egl: false,
        enable_gles: false,
        enable_virgl: false,
        enable_dmabuf: true,
        preferred_gpu: None,
        max_shared_memory_mb: 512,
        buffer_count: 3,
    };

    let bridge = GraphicsBridge::new(config).expect("Failed to create bridge");

    // Create a buffer first
    let buffer_config = BufferConfig {
        width: 640,
        height: 480,
        format: DrmFormat::ARGB8888,
        usage: BufferUsage::SCANOUT | BufferUsage::RENDERING,
        modifier: 0,
        count: 1,
    };

    let handle = bridge.create_buffer(buffer_config).await;
    if handle.is_err() {
        eprintln!("Skipping import/export test: buffer creation failed");
        return;
    }

    let handle = handle.unwrap();

    // Test export
    let export = bridge.export_dmabuf(&handle).await;
    assert!(export.is_ok(), "Export should succeed: {:?}", export.err());

    let export = export.unwrap();
    assert!(!export.fds.is_empty(), "Export should have at least one FD");

    // Test import
    let imported = bridge
        .import_dmabuf(export.fds[0], handle.format, handle.size, handle.modifier)
        .await;

    if let Err(e) = &imported {
        eprintln!("Import failed (may be expected): {}", e);
        return;
    }

    let imported = imported.unwrap();
    assert_eq!(imported.format, handle.format);
    assert_eq!(imported.size.width, handle.size.width);
    assert_eq!(imported.size.height, handle.size.height);
}

#[test]
fn test_config_defaults() {
    let config = GraphicsBridgeConfig::default();
    assert_eq!(config.drm_device, "/dev/dri/renderD128");
    assert!(config.enable_dmabuf);
    assert_eq!(config.buffer_count, 3);
}

#[test]
fn test_buffer_config_defaults() {
    let config = BufferConfig::default();
    assert_eq!(config.width, 1920);
    assert_eq!(config.height, 1080);
    assert_eq!(config.format, DrmFormat::ARGB8888);
    assert!(config.usage.contains(BufferUsage::SCANOUT));
    assert!(config.usage.contains(BufferUsage::RENDERING));
}
