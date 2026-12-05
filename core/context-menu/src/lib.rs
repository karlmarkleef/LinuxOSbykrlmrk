//! Context menu model for Mark Linux desktop.
//!
//! Defines context menu items for desktop, file manager, application icons,
//! and taskbar right-clicks. No GTK4 dependency; pure std library.

/// A single context menu item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuItem {
    /// A selectable action with a label and an identifier.
    Action { label: String, action_id: String },
    /// A separator line.
    Separator,
    /// A submenu with a label and child items.
    Submenu { label: String, items: Vec<MenuItem> },
    /// A disabled/grayed-out item.
    Disabled { label: String },
}

/// A complete context menu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContextMenu {
    pub title: Option<String>,
    pub items: Vec<MenuItem>,
}

impl ContextMenu {
    /// Create an empty context menu.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add an action item.
    pub fn action(mut self, label: &str, action_id: &str) -> Self {
        self.items.push(MenuItem::Action {
            label: label.to_owned(),
            action_id: action_id.to_owned(),
        });
        self
    }

    /// Add a separator.
    pub fn separator(mut self) -> Self {
        self.items.push(MenuItem::Separator);
        self
    }

    /// Add a submenu.
    pub fn submenu(mut self, label: &str, items: Vec<MenuItem>) -> Self {
        self.items.push(MenuItem::Submenu {
            label: label.to_owned(),
            items,
        });
        self
    }

    /// Add a disabled item.
    pub fn disabled(mut self, label: &str) -> Self {
        self.items.push(MenuItem::Disabled {
            label: label.to_owned(),
        });
        self
    }

    /// Set the menu title.
    pub fn title(mut self, title: &str) -> Self {
        self.title = Some(title.to_owned());
        self
    }
}

/// Desktop right-click menu items.
pub fn desktop_menu() -> ContextMenu {
    ContextMenu::new()
        .title("Desktop")
        .action("View", "desktop.view")
        .submenu(
            "Sort By",
            vec![
                MenuItem::Action {
                    label: "Name".to_owned(),
                    action_id: "desktop.sort.name".to_owned(),
                },
                MenuItem::Action {
                    label: "Type".to_owned(),
                    action_id: "desktop.sort.type".to_owned(),
                },
                MenuItem::Action {
                    label: "Date Modified".to_owned(),
                    action_id: "desktop.sort.date".to_owned(),
                },
            ],
        )
        .action("Refresh", "desktop.refresh")
        .separator()
        .submenu(
            "New",
            vec![
                MenuItem::Action {
                    label: "Folder".to_owned(),
                    action_id: "desktop.new.folder".to_owned(),
                },
                MenuItem::Disabled {
                    label: "Document".to_owned(),
                },
            ],
        )
        .separator()
        .action("Display Settings", "desktop.display-settings")
        .action("Personalize", "desktop.personalize")
        .action("Desktop Settings", "desktop.settings")
        .action("Open Terminal Here", "desktop.open-terminal")
}

/// File manager right-click menu for files and folders.
pub fn file_menu() -> ContextMenu {
    ContextMenu::new()
        .title("File")
        .action("Open", "file.open")
        .action("Open With", "file.open-with")
        .action("Cut", "file.cut")
        .action("Copy", "file.copy")
        .action("Paste", "file.paste")
        .action("Rename", "file.rename")
        .action("Delete", "file.delete")
        .separator()
        .submenu(
            "Compress / Extract",
            vec![
                MenuItem::Disabled {
                    label: "Compress".to_owned(),
                },
                MenuItem::Disabled {
                    label: "Extract".to_owned(),
                },
            ],
        )
        .separator()
        .action("Properties", "file.properties")
}

/// File manager right-click menu for empty areas.
pub fn file_empty_area_menu() -> ContextMenu {
    ContextMenu::new()
        .title("File Manager")
        .action("New Folder", "file.new-folder")
        .action("Paste", "file.paste")
        .action("Refresh", "file.refresh")
        .separator()
        .submenu(
            "Sort By",
            vec![
                MenuItem::Action {
                    label: "Name".to_owned(),
                    action_id: "file.sort.name".to_owned(),
                },
                MenuItem::Action {
                    label: "Type".to_owned(),
                    action_id: "file.sort.type".to_owned(),
                },
                MenuItem::Action {
                    label: "Date Modified".to_owned(),
                    action_id: "file.sort.date".to_owned(),
                },
            ],
        )
        .submenu(
            "View",
            vec![
                MenuItem::Action {
                    label: "Large Icons".to_owned(),
                    action_id: "file.view.large".to_owned(),
                },
                MenuItem::Action {
                    label: "Medium Icons".to_owned(),
                    action_id: "file.view.medium".to_owned(),
                },
                MenuItem::Action {
                    label: "Small Icons".to_owned(),
                    action_id: "file.view.small".to_owned(),
                },
            ],
        )
}

/// Application icon right-click menu.
pub fn app_icon_menu() -> ContextMenu {
    ContextMenu::new()
        .title("Application")
        .action("Open", "app.open")
        .action("Open New Window", "app.open-new-window")
        .action("Pin to Taskbar", "app.pin-taskbar")
        .action("Add to Favorites", "app.add-favorites")
        .separator()
        .action("Uninstall", "app.uninstall")
        .action("Properties", "app.properties")
}

/// Taskbar right-click menu.
pub fn taskbar_menu() -> ContextMenu {
    ContextMenu::new()
        .title("Taskbar")
        .action("Taskbar Settings", "taskbar.settings")
        .action("Control Center Settings", "taskbar.control-center-settings")
        .action("Open Mark Settings", "taskbar.open-settings")
        .separator()
        .submenu(
            "Layout",
            vec![
                MenuItem::Action {
                    label: "Bottom".to_owned(),
                    action_id: "taskbar.layout.bottom".to_owned(),
                },
                MenuItem::Action {
                    label: "Top".to_owned(),
                    action_id: "taskbar.layout.top".to_owned(),
                },
                MenuItem::Action {
                    label: "Left".to_owned(),
                    action_id: "taskbar.layout.left".to_owned(),
                },
                MenuItem::Action {
                    label: "Right".to_owned(),
                    action_id: "taskbar.layout.right".to_owned(),
                },
            ],
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_menu_has_view_and_refresh() {
        let menu = desktop_menu();
        assert_eq!(menu.title.as_deref(), Some("Desktop"));
        assert!(
            menu.items
                .iter()
                .any(|i| matches!(i, MenuItem::Action { label, .. } if label == "View"))
        );
        assert!(
            menu.items
                .iter()
                .any(|i| matches!(i, MenuItem::Action { label, .. } if label == "Refresh"))
        );
    }

    #[test]
    fn file_empty_area_menu_has_new_folder_and_refresh() {
        let menu = file_empty_area_menu();
        assert!(
            menu.items
                .iter()
                .any(|i| matches!(i, MenuItem::Action { label, .. } if label == "New Folder"))
        );
        assert!(
            menu.items
                .iter()
                .any(|i| matches!(i, MenuItem::Action { label, .. } if label == "Refresh"))
        );
    }

    #[test]
    fn app_icon_menu_has_open_and_uninstall() {
        let menu = app_icon_menu();
        assert!(
            menu.items
                .iter()
                .any(|i| matches!(i, MenuItem::Action { label, .. } if label == "Open"))
        );
        assert!(
            menu.items
                .iter()
                .any(|i| matches!(i, MenuItem::Action { label, .. } if label == "Uninstall"))
        );
    }

    #[test]
    fn builder_chain_works() {
        let menu = ContextMenu::new()
            .title("Test")
            .action("Action 1", "a1")
            .separator()
            .action("Action 2", "a2");
        assert_eq!(menu.title.as_deref(), Some("Test"));
        assert_eq!(menu.items.len(), 3);
        assert!(matches!(menu.items[1], MenuItem::Separator));
    }
}
