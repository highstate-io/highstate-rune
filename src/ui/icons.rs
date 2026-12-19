//! Shared 16-point line icons. Paths stay vector at every backing scale.

use rune::Icon;
pub use rune_kit::glyphs::{
    CHECK, CHEVRON_LEFT, CHEVRON_RIGHT, CIRCLE_CHECK, CIRCLE_X, CLOCK, CLOSE, COPY, EYE, EYE_OFF,
    FIT, INFO, LOCK, MINUS, PLUS, SEARCH, WARNING,
};

macro_rules! path {
    ($name:ident, $d:literal) => {
        pub static $name: Icon = Icon {
            name: concat!("highstate-", stringify!($name)),
            view: 16.0,
            body: concat!(
                r#"<path fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round" d=""#,
                $d,
                r#""/>"#
            ),
        };
    };
}

path!(
    GRID,
    "M2 2H6.5V6.5H2ZM9.5 2H14V6.5H9.5ZM2 9.5H6.5V14H2ZM9.5 9.5H14V14H9.5Z"
);
path!(
    BUTTON,
    "M2 7V4Q2 3 3 3H13Q14 3 14 4V9Q14 10 13 10H11M2 10H5M6 6.5L9 14L10 11L13 10Z"
);
path!(
    FIELD,
    "M5 4H2V12H5M11 4H14V12H11M6.5 2H9.5M8 2V14M6.5 14H9.5"
);
path!(
    TOGGLE,
    "M5 4H11A4 4 0 0 1 11 12H5A4 4 0 0 1 5 4ZM10.5 6.5A1.5 1.5 0 1 0 10.5 9.5A1.5 1.5 0 1 0 10.5 6.5Z"
);
path!(
    LAYERS,
    "M1.5 5L8 1.75L14.5 5L8 8.25ZM1.5 8L8 11.25L14.5 8M1.5 11L8 14.25L14.5 11"
);
path!(
    COLORS,
    "M8 1.75C4.55 1.75 1.75 4.55 1.75 8S4.55 14.25 8 14.25H9Q10 14 9.5 13L9 12Q8 10 10.5 10H12C15.75 10 14.5 1.75 8 1.75ZM4.75 7H4.8M7.5 4.75H7.55M11 6H11.05M5.5 10H5.55"
);
path!(TYPE, "M2 5V2.5H14V5M8 3V13.5M5 13.5H11");
path!(
    SHAPES,
    "M5 1.75L8.25 7.25H1.75ZM2 10H6V14H2ZM11.5 9A2.5 2.5 0 1 0 11.5 14A2.5 2.5 0 1 0 11.5 9Z"
);
path!(
    RULER,
    "M1.5 10L10 1.5L14.5 6L6 14.5ZM4 8L5.5 9.5M6.5 5.5L8 7M9 3L10.5 4.5"
);
path!(
    SUN,
    "M8 5A3 3 0 1 1 8 11A3 3 0 1 1 8 5ZM8 1V2.5M8 13.5V15M1 8H2.5M13.5 8H15M3 3L4 4M12 12L13 13M3 13L4 12M12 4L13 3"
);
path!(
    MOON,
    "M13.75 9.25A6 6 0 1 1 6.75 2.25A5.5 5.5 0 0 0 13.75 9.25Z"
);
path!(SYSTEM, "M1.5 2.5H14.5V11.5H1.5ZM8 11.5V14M5.5 14H10.5");
path!(RESET, "M2.25 2.5V6H5.75M2.5 6A5.75 5.75 0 1 1 2.75 10.5");
path!(MENU, "M2 3.5H14M2 8H14M2 12.5H14");
path!(MORE, "M3 8H3.5M7.75 8H8.25M12.5 8H13");
path!(
    BELL,
    "M2.5 11.5H13.5L12 9V6A4 4 0 0 0 4 6V9L2.5 11.5ZM6.5 13.5Q8 15 9.5 13.5"
);
path!(
    TRASH,
    "M2 4H14M6 4V2H10V4M3.5 4L4.25 14H11.75L12.5 4M6.5 7V11M9.5 7V11"
);
path!(
    BOX,
    "M2 4.75L8 1.5L14 4.75V11.25L8 14.5L2 11.25ZM2 4.75L8 8L14 4.75M8 8V14.5M5 3.25L11 6.25"
);
path!(DIALOG, "M2 2.5H14V12H7L4 14V12H2ZM5 6H11M5 8.5H9");
path!(ARROW_UP_RIGHT, "M3 13L13 3M5 3H13V11");
