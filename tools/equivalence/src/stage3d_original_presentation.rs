use serde_json::Value;
// Source: D:/MySoftware/Datenburg/rust/datenburg_accel/src/carbon_plot_layout.rs:852-894
// Source file SHA-256: 1371d783abdd235b11bbfac147aa8d9be01511e73b42c1a75e2f270818d06e35
pub fn presentation_profile(theme: &str) -> Value {
    if theme == "sidebar" {
        return serde_json::json!({
            "control_height": 25, "gap": 5, "label_width": 75,
            "footer_inset": 15,
            "panel": "#F2F2F2", "surface": "#FAFAFA", "border": "#D0D0D0",
            "text": "#333333", "muted": "#666666", "selection": "#E2E2E2",
            "button_bottom": "#E6E6E6", "button_border": "#B8B8B8",
            "button_active": "#555555", "button_pressed": "#D9D9D9"
        });
    }
    if theme != "publication" {
        return serde_json::json!({});
    }
    serde_json::json!({
        "colors": {
            "canvas_bg": "#FFFFFF", "plot_bg": "#FFFFFF",
            "axis": "#111111", "grid": "#D9D9D9", "text": "#111111",
            "subtext": "#111111", "hud_bg": "#FFFFFFF0",
            "hud_border": "#94A3B8", "accent": "#234E70",
            "legend_bg": "#00FFFFFF", "legend_border": "#00111111",
            "marker_ring": "#FFFFFF"
        },
        "font_family": "Arial", "fonts": {"title": 13, "label": 11, "tick": 10, "legend": 10},
        "open_axes": true, "legend_left": true, "legend_frame": false,
        "solid_bars": true, "nice_x_ticks": true,
        "defaults": {"show_grid": false, "show_labels": false},
        "plot_edit": {
            "font_family": "Arial", "tick_font_family": "Arial", "legend_font_family": "Arial",
            "font_size_label": 11, "font_size_tick": 10, "legend_font_size": 10,
            "axis_label_bold": false, "tick_bold": false, "legend_bold": false,
            "axis_label_italic": false, "tick_italic": false, "legend_italic": false,
            "graph_background_color": "#FFFFFF", "axis_label_color": "#111111",
            "tick_color": "#111111", "axis_border_color": "#111111", "axis_border_width": 1.1,
            "graph_background_opacity": 100, "axis_label_opacity": 100,
            "tick_opacity": 100, "axis_border_opacity": 100,
            "legend_background_color": "#FFFFFF", "legend_background_opacity": 0,
            "legend_text_color": "#111111", "legend_border_color": "#111111",
            "legend_border_width": 0
        }
    })
}
