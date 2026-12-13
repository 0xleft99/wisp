// Copyright (C) 2023-2026  Lightpanda (Selecy SAS)
//
// Francis Bouvier <francis@lightpanda.io>
// Pierre Tachoire <pierre@lightpanda.io>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as
// published by the Free Software Foundation, either version 3 of the
// License, or (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

//! Virtual monitor and the browser window placed on it.
//!
//! Same shape as Chromium's headless Ozone screen: a maximized desktop
//! window, with the page living in the content box under the toolbar.
//! Nothing here is mapped to a window on the machine. The agent reads the
//! geometry and the screenshot of the content box.

/// Monitor, CSS pixels.
pub const screen_width: u32 = 1920;
pub const screen_height: u32 = 1080;

/// Windows taskbar along the bottom. The work area is the rest.
pub const taskbar: u32 = 40;
pub const avail_width: u32 = screen_width;
pub const avail_height: u32 = screen_height - taskbar;

/// Tab strip plus toolbar, bookmarks bar hidden. Chromium's desktop browser
/// view is about this tall on Windows at 100% scale.
pub const chrome_top: u32 = 87;

/// Maximized window: it fills the work area and does not cover the taskbar.
pub const outer_width: u32 = avail_width;
pub const outer_height: u32 = avail_height;

/// Page viewport. The toolbar sits above this box, inside the window.
pub const content_width: u32 = outer_width;
pub const content_height: u32 = outer_height - chrome_top;

/// Window origin on the virtual monitor. A maximized window is at the origin.
pub const window_x: i32 = 0;
pub const window_y: i32 = 0;
