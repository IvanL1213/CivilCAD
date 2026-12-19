use rune::Icon;

// Draw and Modify use the same 24 point grid so tool silhouettes align.
macro_rules! symbol {
 ($name:literal,$path:literal)=>{&Icon{name:$name,view:24.,body:concat!(r#"<path fill="none" stroke="currentColor" stroke-width="1.65" stroke-linejoin="round" stroke-linecap="round" d=""#,$path,r#""/>"#)}};
}
pub(super) fn symbol(key: &str) -> Option<&'static Icon> {
    Some(match key {
        "z" => symbol!("undo", "M9 5L3 11L9 17M3 11H14Q21 11 21 19"),
        "y" => symbol!("redo", "M15 5L21 11L15 17M21 11H10Q3 11 3 19"),
        "s" => symbol!("save", "M4 3H17L21 7V21H3V3ZM7 3V9H16V3M7 21V14H17V21"),
        "v" => symbol!("select", "M4 3L20 13L13 14L10 21Z"),
        "b" => symbol!("beam", "M2 4H22V9H2ZM4 9V20H7V9M17 9V20H20V9"),
        "footing" => symbol!("footing", "M9 3H15V13H9ZM5 13H19V16H5ZM2 16H22V21H2Z"),
        "k" => symbol!(
            "column",
            "M4 3H20V6H4ZM4 18H20V21H4ZM7 6V18M17 6V18M12 6V18"
        ),
        "stair" => symbol!("stair", "M2 20H7V15H12V10H17V5H22M3 12L12 3M5 3H12V10"),
        "roof" => symbol!(
            "roof",
            "M2 15L9 6H16L22 15H2ZM9 6L6 15M16 6L18 15M4 15V19H20V15"
        ),
        "w" => symbol!("wall", "M3 20V4H21V9H8V20ZM3 9H8M8 4V9M14 4V9M3 15H8"),
        "door" => symbol!("door", "M2 20H22M5 20V4H18V20M5 4L14 7V22L5 20M11 13V14"),
        "window" => symbol!("window", "M3 4H21V20H3ZM12 4V20M3 12H21"),
        "o" => symbol!("ortho", "M4 3V20H21M4 13H11V20"),
        "g" => symbol!("grid", "M7 2V22M17 2V22M2 7H22M2 17H22"),
        "d" => symbol!(
            "measure",
            "M3 16L16 3L21 8L8 21ZM7 12L10 15M10 9L12 11M13 6L16 9"
        ),
        "3" => symbol!(
            "model",
            "M3 7L12 2L21 7V17L12 22L3 17ZM3 7L12 12L21 7M12 12V22"
        ),
        "reset" => symbol!(
            "fit",
            "M3 9V3H9M15 3H21V9M21 15V21H15M9 21H3V15M9 9H15V15H9Z"
        ),
        "m" => symbol!(
            "move",
            "M12 2V22M2 12H22M9 5L12 2L15 5M9 19L12 22L15 19M5 9L2 12L5 15M19 9L22 12L19 15"
        ),
        "c" => symbol!("copy", "M8 8H21V21H8ZM4 16H3V3H16V4"),
        "r" => symbol!("resize", "M3 14V21H10M14 3H21V10M21 3L3 21"),
        "p" => symbol!("offset", "M2 17L17 2M7 22L22 7M8 8L16 16M12 16H16V12"),
        "l" => symbol!(
            "length",
            "M3 5V19M21 5V19M3 12H21M7 8L3 12L7 16M17 8L21 12L17 16"
        ),
        "t" => symbol!("trim", "M3 16H21M8 3V16M8 19V21M16 3V16"),
        "x" => symbol!("split", "M2 9H9V15H2ZM15 9H22V15H15ZM12 3V21"),
        "j" => symbol!("join", "M2 9H22V15H2ZM7 3L12 7L17 3M12 7V3"),
        "delete" => symbol!(
            "delete",
            "M3 6H21M9 6V3H15V6M5 6L7 21H17L19 6M10 10V17M14 10V17"
        ),
        _ => return None,
    })
}
