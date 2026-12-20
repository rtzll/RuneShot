use rune::Icon;

macro_rules! glyph {
    ($id:ident, $body:literal) => {
        pub static $id: Icon = Icon {
            name: stringify!($id), view: 24.,
            body: concat!(r#"<g fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">"#,$body,"</g>"),
        };
    };
}

glyph!(
    LOGO,
    r#"<path stroke-width="2.4" d="M3 8V6Q3 3 6 3H8M16 3H18Q21 3 21 6V8M21 16V18Q21 21 18 21H16M8 21H6Q3 21 3 18V16"/><circle cx="12" cy="12" r="4.3" stroke-width="2.4"/>"#
);
glyph!(
    AREA,
    r#"<path d="M3 7V5Q3 3 5 3H7M11 3H13M17 3H19Q21 3 21 5V7M3 11V13M21 11V12M3 17V19Q3 21 5 21H7M11 21H12M12 12L22 15.5 17.7 17.5 15.5 22Z"/>"#
);
glyph!(
    WINDOW,
    r#"<rect x="2" y="4" width="20" height="16" rx="3"/><path d="M2 9H22M5 6.5H5.1M8 6.5H8.1"/>"#
);
glyph!(
    SCREEN,
    r#"<rect x="2" y="3.5" width="20" height="14" rx="2.5"/><path d="M12 18V21M8 21H16"/>"#
);
glyph!(
    FOLDER,
    r#"<path d="M3 19V6Q3 4 5 4H10L12 7H19Q21 7 21 9V10M3 19L5.5 11H22L19.5 20H4Z"/>"#
);
glyph!(
    PASTE,
    r#"<rect x="8" y="2" width="8" height="5" rx="2"/><path d="M7 5H5Q3 5 3 7V19Q3 21 5 21H17Q19 21 19 19V7Q19 5 17 5H16M8 12H14M8 16H13"/>"#
);
glyph!(
    CLOCK,
    r#"<circle cx="12" cy="13.5" r="8"/><path d="M12 13.5V9M10 2H14M19 7L20.5 5.5"/>"#
);
glyph!(
    HISTORY,
    r#"<path d="M3.3 10A9 9 0 1 1 4 16M3 5V10H8M12 7V12L15 14"/>"#
);
glyph!(
    COPY,
    r#"<rect x="8" y="8" width="13" height="13" rx="2.5"/><path d="M5 16Q3 16 3 14V5Q3 3 5 3H14Q16 3 16 5"/>"#
);
glyph!(
    SAVE,
    r#"<path d="M12 3V15M7 10L12 15 17 10M3 15V19Q3 21 5 21H19Q21 21 21 19V15"/>"#
);
glyph!(
    ARROW,
    r#"<path stroke-width="2.2" d="M4 20L20 4M9 4H20V15"/>"#
);
glyph!(BOX, r#"<rect x="3" y="5" width="18" height="14" rx="2"/>"#);
glyph!(OVAL, r#"<ellipse cx="12" cy="12" rx="10" ry="8"/>"#);
glyph!(
    PEN,
    r#"<path d="M3 21L4 15.5 16.5 3Q18 1.5 20.5 4Q22 6 20.5 7.5L8.5 20Z M14 6L18 10"/>"#
);
glyph!(
    HIGHLIGHT,
    r#"<path d="M4 14L15 3L21 9L10 20ZM6 16L3 19H9M13 21H21"/>"#
);
glyph!(
    REDACT,
    r#"<path d="M3 5H21M3 19H15"/><rect x="2" y="9" width="20" height="6" rx="1" fill="currentColor"/>"#
);
glyph!(
    CROP,
    r#"<path d="M6 2V16Q6 18 8 18H22M2 6H16Q18 6 18 8V22"/>"#
);
glyph!(
    UNDO,
    r#"<path d="M4 10H15C23 10 23 20 15 20H11M9 5L4 10 9 15"/>"#
);
glyph!(
    REDO,
    r#"<path d="M20 10H9C1 10 1 20 9 20H13M15 5L20 10 15 15"/>"#
);
glyph!(BACK, r#"<path d="M15 5L8 12 15 19"/>"#);
glyph!(NEXT, r#"<path d="M9 5L16 12 9 19"/>"#);
glyph!(
    CHECK,
    r#"<path stroke-width="2.4" d="M4.5 12.5L9.5 17.5L20 6.5"/>"#
);
glyph!(CLOSE, r#"<path d="M6 6L18 18M6 18L18 6"/>"#);
glyph!(PLUS, r#"<path d="M12 4V20M4 12H20"/>"#);
glyph!(
    DROP,
    r#"<path d="M4 5V18Q4 20 6 20H19Q21 20 21 18V5M9 11L12 14 15 11M12 14V3"/>"#
);

glyph!(
    SPOTLIGHT,
    r#"<rect x="2.5" y="4" width="19" height="16" rx="3"/><rect x="7" y="8" width="10" height="8" rx="1.5" fill="currentColor" stroke="none"/>"#
);
glyph!(
    PIXELATE,
    r#"<path stroke="none" fill="currentColor" d="M3 3h6v6H3zM15 3h6v6h-6zM9 9h6v6H9zM3 15h6v6H3zM15 15h6v6h-6z"/><rect x="3" y="3" width="18" height="18" rx="1"/>"#
);

glyph!(
    COPY_TEXT,
    r#"<path d="M3 8V5Q3 3 5 3H8M16 3H19Q21 3 21 5V8M21 16V19Q21 21 19 21H16M8 21H5Q3 21 3 19V16M7.5 9V7.5H16.5V9M12 7.5V17M10 17H14"/>"#
);
glyph!(
    NUMBER,
    r#"<circle cx="12" cy="12" r="9"/><path d="M10 10l2-2v8m-2 0h4"/>"#
);
glyph!(TEXT, r#"<path d="M5 7V4h14v3M12 4v16m-4 0h8"/>"#);
