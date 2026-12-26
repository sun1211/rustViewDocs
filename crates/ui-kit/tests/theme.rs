//! Tokens, component styles, icons and fonts against the design file and `$SRC` (card P5-01, ARCHITECTURE §21.2).
//! The `design-styles` cases are ported as §21.2 says: the style table stands where `viewdocs.css` stood.
#![allow(clippy::unwrap_used, clippy::panic)]

mod theme {
    use std::collections::BTreeMap;

    use vd_ui_kit::style::{self, Decl, Len, Line, LineStyle, Paint, design};
    use vd_ui_kit::theme::{
        self, AppTheme, ColorToken, Gradient, PaperTheme, Rgba, ShadowLayer, TokenValue, resolve_theme, token,
    };

    /// The design file, the source of truth for how the app looks.
    const DESIGN: &str = include_str!("../../../docs/design/viewdocs-design-system.html");

    /// The design's stylesheet.
    fn design_css() -> &'static str {
        DESIGN.split_once("<style>").unwrap().1.split_once("</style>").unwrap().0
    }

    /// The design's `tokens-json` block.
    fn tokens_json() -> serde_json::Value {
        let open = r#"<script id="tokens-json" type="application/json">"#;
        let body = DESIGN.split_once(open).unwrap().1.split_once("</script>").unwrap().0;
        serde_json::from_str(body).unwrap()
    }

    /// `#RRGGBB` or `#RRGGBBAA` of the design as `0xRRGGBBAA`.
    fn hex(value: &str) -> Rgba {
        let digits = value.strip_prefix('#').unwrap();
        // Digits after `#`, read as one number
        let number = u32::from_str_radix(digits, 16).unwrap();
        // Six digits mean an opaque colour
        match digits.len() {
            6 => Rgba(number * 256 + 255),
            8 => Rgba(number),
            _ => panic!("unexpected colour {value}"),
        }
    }

    /// `12px` as 12.
    fn px(value: &str) -> f32 {
        value.strip_suffix("px").unwrap_or(value).parse().unwrap()
    }

    /// A design shadow, `x y blur colour` layers separated by commas.
    fn shadow(value: &str) -> Vec<ShadowLayer> {
        value
            // One shadow token may stack two layers
            .split(", ")
            .map(|layer| {
                let [x, y, blur, color] = layer.split(' ').collect::<Vec<_>>()[..] else { panic!("{layer}") };
                ShadowLayer { x: px(x), y: px(y), blur: px(blur), color: hex(color) }
            })
            // Every layer, in the order written
            .collect()
    }

    /// A font stack without its quotes.
    fn families(value: &str) -> Vec<String> {
        value.split(',').map(|f| f.trim().trim_matches('"').to_owned()).collect()
    }

    /// The custom properties of one theme block of the design's stylesheet.
    fn block(head: &str) -> BTreeMap<String, String> {
        let body = design_css().split_once(&format!("{head}{{")).unwrap().1.split_once('}').unwrap().0;
        // Each `--name:value` pair of the one-line block
        body.split(';')
            .filter_map(|part| part.split_once(':'))
            .map(|(name, value)| (name.trim().to_owned(), value.trim().to_owned()))
            .collect()
    }

    /// Whether the table's token says what the design's CSS value says.
    fn same(token: TokenValue, value: &str) -> bool {
        // The table says which kind of value the CSS text must be
        match token {
            TokenValue::Color(color) => color == hex(value),
            TokenValue::Px(number) => number == px(value),
            TokenValue::Int(number) => number.to_string() == value,
            TokenValue::Shadow(layers) => layers == shadow(value).as_slice(),
            TokenValue::Fonts(fonts) => fonts == families(value).as_slice(),
            // The gradient is rebuilt in the CSS spelling of the design
            TokenValue::Gradient(Gradient { angle_deg, stops }) => {
                let written: Vec<String> =
                    stops.iter().map(|(hue, at)| format!("var(--{}) {at}%", hue.name())).collect();
                value == format!("linear-gradient({angle_deg}deg,{})", written.join(","))
            }
        }
    }

    // Ported: packages/ui-dom/test/design-styles.test.ts "[F-UI-17] contains every .vd-* rule of the design sheet with all of its declarations"
    #[test]
    fn f_ui_17_contains_every_vd_rule_of_the_design_sheet_with_all_of_its_declarations() {
        // First that the sheet was read, then that nothing is missing
        let wanted = design::selectors(DESIGN).unwrap();
        assert!(wanted.len() > 150, "the design sheet was read: {}", wanted.len());
        assert_eq!(design::check(DESIGN).unwrap(), Vec::<String>::new());
        // Every design rule is either an entry or listed as not shown, never both and never neither
        for selector in &wanted {
            let listed = style::NOT_SHOWN.iter().any(|(s, _)| s == selector);
            assert_ne!(style::rule(selector).is_some(), listed, "{selector}");
        }
        assert_eq!(style::RULES.len() + style::NOT_SHOWN.len(), wanted.len());
    }

    #[test]
    fn f_ui_17_only_phone_rules_are_left_out_and_each_says_why() {
        // The phone-only groups of the design sheet (design README, "Mobile group" and the settings sheet)
        let phone = [
            ".vd-mobile ",
            ".vd-sheet ",
            ".vd-sheet__",
            ".vd-sheet--",
            ".vd-mnav",
            ".vd-search--mobile",
            ".vd-seg",
            ".vd-switch",
            ".vd-setlabel",
            ".vd-setgroup",
            ".vd-setrow",
        ];
        for (selector, reason) in style::NOT_SHOWN {
            assert!(*selector == ".vd-sheet" || phone.iter().any(|p| selector.starts_with(p)), "{selector}");
            assert!(reason.len() > 20, "{selector}: {reason}");
            assert!(design::selectors(DESIGN).unwrap().iter().any(|s| s == selector), "{selector} is gone");
        }
        // A rule cannot join the list unnoticed
        assert_eq!(style::NOT_SHOWN.len(), 43);
        // Rules that look alike but are on the desktop
        for shown in [".vd-sheettab", ".vd-sheettabs", ".vd-sheetrow", ".vd-drawer", ".vd-drawerscrim"] {
            assert!(style::rule(shown).is_some(), "{shown}");
        }
    }

    // Ported: packages/ui-dom/test/design-styles.test.ts "[F-UI-17] the three newer components are in the design sheet and in the app: document tabs, notification toast, confirm dialog"
    #[test]
    fn f_ui_17_the_three_newer_components_are_in_the_design_sheet_and_in_the_app() {
        // Tab strip and tab, toast, dialog badge and subject box
        let design = design::selectors(DESIGN).unwrap();
        // Each must be in both places
        for selector in
            [".vd-tabstrip", ".vd-doctab", ".vd-doctab.is-active", ".vd-toast", ".vd-modal__badge", ".vd-modal__detail"]
        {
            assert!(design.iter().any(|s| s == selector), "{selector} in the design");
            assert!(style::rule(selector).is_some(), "{selector} in the app");
        }
    }

    // Ported: packages/ui-dom/test/design-styles.test.ts "[F-UI-02] every custom property the design sheet defines on :root and for the dark theme equals the app's theme variable"
    #[test]
    fn f_ui_02_every_custom_property_of_the_design_sheet_equals_the_app_theme_value() {
        // The shared and light variables, then the dark colours
        let light = block(r#":root,[data-theme="light"]"#);
        let dark = block(r#"[data-theme="dark"]"#);
        assert!(light.len() > 60, "the :root block was read");
        assert!(dark.len() > 30, "the dark block was read");
        // Names are compared without the leading `--`
        for (theme, variables) in [(AppTheme::Light, light), (AppTheme::Dark, dark)] {
            let mismatch: Vec<String> = variables
                .iter()
                .filter(|(name, value)| !token(&name[2..], theme).is_some_and(|t| same(t, value)))
                .map(|(name, value)| format!("{name}: design {value}, app {:?}", token(&name[2..], theme)))
                .collect();
            assert_eq!(mismatch, Vec::<String>::new(), "{theme:?}");
        }
    }

    // Ported: packages/ui-dom/test/logic.test.ts "[F-UI-02] the colour tokens equal the design system's own token export, for both themes"
    #[test]
    fn f_ui_02_the_colour_tokens_equal_the_design_token_export_for_both_themes() {
        // The export is the JSON the design tool wrote, not the stylesheet
        let json = tokens_json();
        let colors = json["color"]["tokens"].as_array().unwrap();
        assert!(colors.len() > 20);
        for wanted in colors {
            let name = wanted["name"].as_str().unwrap();
            for (theme, key) in [(AppTheme::Light, "light"), (AppTheme::Dark, "dark")] {
                let value = hex(wanted["value"][key].as_str().unwrap());
                assert_eq!(token(name, theme), Some(TokenValue::Color(value)), "{name} {key}");
            }
        }
        // No colour the design does not have
        assert_eq!(ColorToken::ALL.len(), colors.len());
        // `applyThemeSource` of `$SRC`: every variable the stylesheet uses is defined by the theme or by the sheet
        for used in design_css().split("var(--").skip(1) {
            let name = used.split(')').next().unwrap();
            let local = design_css().contains(&format!("--{name}:"));
            assert!(local || token(name, AppTheme::Light).is_some(), "--{name}");
        }
    }

    #[test]
    fn f_ui_02_every_other_token_of_the_export_equals_the_theme() {
        let json = tokens_json();
        // Lengths, layers, shadows and layer numbers
        let mut checked = 0;
        for group in ["spacing", "radius", "shadow", "size", "zIndex"] {
            for wanted in json[group]["tokens"].as_array().unwrap() {
                let (name, value) = (wanted["name"].as_str().unwrap(), wanted["value"].as_str().unwrap());
                let found = token(name, AppTheme::Dark).unwrap_or_else(|| panic!("no token {name}"));
                assert!(same(found, value), "{name}: design {value}, app {found:?}");
                checked += 1;
            }
        }
        // 6 spacing, 6 radius, 4 shadow, 10 size, 6 layer tokens
        assert_eq!(checked, 32);
        // Font stacks, then the type styles
        for (family, value) in json["type"]["families"].as_object().unwrap() {
            let found = token(&format!("font-{family}"), AppTheme::Light).unwrap();
            assert!(same(found, value.as_str().unwrap()), "{family}");
        }
        let mut styles = 0;
        for group in json["type"]["groups"].as_array().unwrap() {
            for wanted in group["styles"].as_array().unwrap() {
                let name = wanted["name"].as_str().unwrap();
                let style = theme::TYPE_STYLES.iter().find(|(n, _)| *n == name).unwrap().1;
                assert_eq!(style.size, px(wanted["fontSize"].as_str().unwrap()), "{name}");
                assert_eq!(style.line, px(wanted["lineHeight"].as_str().unwrap()), "{name}");
                assert_eq!(u64::from(style.weight), wanted["fontWeight"].as_u64().unwrap(), "{name}");
                assert_eq!(style.mono, group["family"] == "mono", "{name}");
                // `.ui-display{…letter-spacing:-.01em}` is the one tracked style
                assert_eq!(style.tracking_em, if name == "ui-display" { -0.01 } else { 0.0 }, "{name}");
                styles += 1;
            }
        }
        assert_eq!(styles, theme::TYPE_STYLES.len());
    }

    // Ported: packages/ui-dom/test/logic.test.ts "[F-UI-02] turns tokens into CSS variables and follows the system theme"
    #[test]
    fn f_ui_02_names_the_tokens_as_the_design_does_and_follows_the_system_theme() {
        let dark = |name: &str| token(name, AppTheme::Dark).unwrap();
        assert_eq!(dark("accent"), TokenValue::Color(Rgba(0x7DA2_FFFF)));
        assert_eq!(dark("topbar-h"), TokenValue::Px(52.0));
        assert_eq!(dark("control"), TokenValue::Px(40.0));
        assert_eq!(dark("space-4"), TokenValue::Px(16.0));
        assert_eq!(dark("radius-pill"), TokenValue::Px(999.0));
        assert_eq!(dark("radius-xl"), TokenValue::Px(28.0));
        let TokenValue::Shadow(card) = dark("shadow-card") else { panic!("a shadow") };
        assert_eq!(card[0].color, Rgba(0x1214_1C0A));
        assert_eq!(dark("action"), TokenValue::Color(Rgba(0xECEE_F5FF)));
        assert_eq!(dark("hue-rose"), TokenValue::Color(Rgba(0xF26B_B2FF)));
        // The gradient names hue tokens in the design's order and positions, so it follows the theme
        let stops: &[_] = &[(ColorToken::HueRose, 0.0), (ColorToken::HueViolet, 45.0), (ColorToken::HueSky, 100.0)];
        assert_eq!(dark("brand-gradient"), TokenValue::Gradient(Gradient { angle_deg: 110.0, stops }));
        assert_eq!(dark("z-modal"), TokenValue::Int(50));
        let TokenValue::Fonts(sans) = dark("font-sans") else { panic!("fonts") };
        assert_eq!(sans[0], "Inter");
        // Nothing saved yet (first launch): the system decides
        assert_eq!(resolve_theme(None, true), AppTheme::Dark);
        assert_eq!(resolve_theme(None, false), AppTheme::Light);
        // A saved choice wins over the system, both ways
        assert_eq!(resolve_theme(Some(AppTheme::Light), true), AppTheme::Light);
        assert_eq!(resolve_theme(Some(AppTheme::Dark), false), AppTheme::Dark);
        assert_eq!(token("no-such-token", AppTheme::Light), None);
        assert_eq!(token("", AppTheme::Light), None);
    }

    #[test]
    fn theme_paper_gaps_focus_ring_and_motion_are_those_of_v1() {
        // `$SRC` packages/tokens: PAPER, PAGE_GAP, CANVAS_PADDING
        assert_eq!(theme::paper(PaperTheme::Light), (Rgba(0xFFFF_FFFF), Rgba(0x0000_00FF)));
        assert_eq!(theme::paper(PaperTheme::Dark), (Rgba(0x1E1E_1EFF), Rgba(0xE6E6_E6FF)));
        assert_eq!(theme::paper(PaperTheme::Sepia), (Rgba(0xF4EC_D8FF), Rgba(0x5B46_36FF)));
        assert_eq!((theme::PAGE_GAP, theme::CANVAS_PADDING), (16.0, 24.0));
        // Design `:focus-visible{outline:2px solid var(--accent);outline-offset:1px}`
        assert!(design_css().contains(":focus-visible{outline:2px solid var(--accent);outline-offset:1px}"));
        assert_eq!((theme::FOCUS_RING_WIDTH, theme::FOCUS_RING_OFFSET), (2.0, 1.0));
        assert_eq!(theme::FOCUS_RING_COLOR, ColorToken::Accent);
        // Design: `transition:background 100ms`, `transform 120ms`, `transition-delay:500ms`, `vd-shake 150ms`,
        // `translateX(±3px)`, `vd-spin 800ms`
        assert_eq!((theme::TRANSITION_MS, theme::SWITCH_TRANSITION_MS, theme::TOOLTIP_DELAY_MS), (100, 120, 500));
        assert_eq!((theme::SHAKE_MS, theme::SHAKE_PX, theme::SPIN_MS), (150, 3.0, 800));
        assert!(
            design_css().contains("@keyframes vd-shake{25%{transform:translateX(-3px)}75%{transform:translateX(3px)}}")
        );
    }

    #[test]
    fn theme_colours_keep_their_alpha_when_drawn_or_mixed() {
        use eframe::egui::Color32;
        // Tokens are straight alpha; egui premultiplies
        assert_eq!(Rgba(0x1214_1C0D).color32(), Color32::from_rgba_unmultiplied(0x12, 0x14, 0x1C, 0x0D));
        assert_eq!(ColorToken::Topbar.color32(AppTheme::Dark), Color32::from_rgb(0x17, 0x1A, 0x22));
        // `color-mix(in srgb, danger 16%, transparent)`: the hue stays, alpha is round(255 * 0.16) = 41
        assert_eq!(Paint::Mix(ColorToken::Danger, 16.0).rgba(AppTheme::Light), Some(Rgba(0xC628_2829)));
        assert_eq!(Paint::Mix(ColorToken::Danger, 0.0).rgba(AppTheme::Light), Some(Rgba(0xC628_2800)));
        assert_eq!(Paint::Mix(ColorToken::Danger, 100.0).rgba(AppTheme::Light), Some(Rgba(0xC628_28FF)));
        assert_eq!(Paint::Transparent.rgba(AppTheme::Light), Some(Rgba(0)));
        assert_eq!(Paint::BrandGradient.rgba(AppTheme::Light), None);
        assert_eq!(Paint::Tone.rgba(AppTheme::Light), None);
    }

    #[test]
    fn theme_a_widget_reads_its_numbers_and_colours_from_the_named_entry() {
        // Design `.vd-btn` and its primary state
        let button = style::VD_BTN;
        assert_eq!(button.height(), Some(Len::Px(36.0)));
        assert_eq!(button.padding(), Some([0.0, 18.0, 0.0, 18.0]));
        assert_eq!((button.gap(), button.radius()), (Some(8.0), Some([12.0; 4])));
        assert_eq!(button.background(), Some(Paint::Token(ColorToken::Topbar)));
        let hairline = Line { width: 1.0, style: LineStyle::Solid, paint: Paint::Token(ColorToken::Border) };
        assert_eq!(button.border(), Some(Some(hairline)));
        let font = button.font().unwrap();
        assert_eq!((font.weight, font.size, font.line, font.mono), (500, 13.0, 20.0, false));
        assert_eq!(style::VD_BTN_IS_PRIMARY.background(), Some(Paint::Token(ColorToken::Action)));
        assert_eq!(style::VD_BTN_IS_PRIMARY.height(), None);
        // Set in two places of the sheet: both are in the one entry
        let thumb = style::rule(".vd-thumb--page .vd-thumb__img").unwrap();
        assert_eq!(thumb.width(), Some(Len::Px(120.0)));
        assert!(thumb.decls.contains(&Decl::AspectRatio(8.5, 11.0)));
        assert_eq!(style::rule(".vd-nothing"), None);
    }

    /// The design with one piece of text replaced; the text must be there, or the test would prove nothing.
    fn changed(from: &str, to: &str) -> String {
        assert_eq!(DESIGN.matches(from).count(), 1, "{from}");
        DESIGN.replace(from, to)
    }

    #[test]
    fn f_ui_17_theme_a_changed_padding_is_reported_with_the_name_of_the_rule() {
        // Card P5-01 Evaluate 4: one padding changed in a copy of the design
        let copy = changed("gap:8px;height:36px;padding:0 18px;", "gap:8px;height:36px;padding:0 19px;");
        let found = design::check(&copy).unwrap();
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with("`.vd-btn` { padding:0 19px }: is missing or different"), "{}", found[0]);
    }

    #[test]
    fn f_ui_17_theme_new_rules_declarations_colours_and_keywords_are_reported() {
        let end = "</style></head>";
        let cases = [
            // A rule without an entry, a comma list naming two, and a rule inside a media query
            (changed(end, ".vd-new{color:var(--text)}</style></head>"), vec!["`.vd-new`: no entry"]),
            (changed(end, ".vd-a,.vd-b{gap:0}</style></head>"), vec!["`.vd-a`: no entry", "`.vd-b`: no entry"]),
            (
                changed(end, "@media(max-width:700px){.vd-btn{gap:8px}}</style></head>"),
                vec!["`@media(max-width:700px) .vd-btn`: no entry"],
            ),
            // A declaration added to a rule, a changed token, a changed keyword, a property the table cannot hold
            (changed(end, ".vd-btn{opacity:.5}</style></head>"), vec!["`.vd-btn` { opacity:.5 }"]),
            (changed(end, ".vd-btn{color:var(--accent)}</style></head>"), vec!["`.vd-btn` { color:var(--accent) }"]),
            (changed(end, ".vd-btn{cursor:help}</style></head>"), vec!["`.vd-btn` { cursor:help }"]),
            (changed(end, ".vd-btn{zoom:2}</style></head>"), vec!["`.vd-btn` { zoom:2 }"]),
        ];
        // Exactly these findings, each naming its rule
        for (copy, wanted) in cases {
            let found = design::check(&copy).unwrap();
            assert_eq!(found.len(), wanted.len(), "{found:?}");
            for (finding, start) in found.iter().zip(&wanted) {
                assert!(finding.starts_with(start), "{finding} / {start}");
            }
        }
    }

    #[test]
    fn f_ui_17_theme_phone_rules_and_comments_change_nothing_and_an_empty_sheet_is_an_error() {
        let copy = changed("</style></head>", "/* .vd-x{gap:1px} */.vd-seg{gap:99px}</style></head>");
        assert_eq!(design::check(&copy).unwrap(), Vec::<String>::new());
        assert_eq!(design::check(""), Err("no <style> block".to_owned()));
        // A truncated file and a sheet without component rules agree with nothing
        assert_eq!(design::check("<style>.vd-btn{gap:8px}"), Err("no <style> block".to_owned()));
        let none = Err("no .vd-* rule in the stylesheet".to_owned());
        assert_eq!(design::check("<style>body{margin:0}</style>"), none);
    }

    mod icons {
        use eframe::egui::{self, Color32, Pos2, Rect, Shape, Vec2};
        use vd_contracts::DocumentKind;
        use vd_ui_kit::icons::{IconName, kind_icon, outline, paint, path_data};

        /// `$SRC` packages/tokens/src/icons.ts: every name with its path.
        fn source() -> Vec<(String, String)> {
            let text = vd_test_support::v1_file("packages/tokens/src/icons.ts").unwrap();
            let body = text.split_once("ICON_PATHS: Readonly").unwrap().1.split_once("\n};").unwrap().0;
            let lines = body.lines().skip(1).filter(|l| !l.trim_start().starts_with("//"));
            // Several entries may share a line: `left: "…", right: "…",`
            let mut found = Vec::new();
            // The entries, comment lines left out
            for line in lines {
                let parts: Vec<&str> = line.split('"').collect();
                for pair in parts.as_chunks::<2>().0 {
                    let name = pair[0].trim_start_matches(',').trim().trim_end_matches(':');
                    found.push((name.to_owned(), pair[1].to_owned()));
                }
            }
            found
        }

        #[test]
        fn theme_every_v1_icon_has_its_v1_path() {
            // 41 names in `$SRC` `IconName`
            let source = source();
            assert_eq!(source.len(), 41);
            for (name, path) in &source {
                assert_eq!(path_data(name), Some(path.as_str()), "{name}");
            }
            // The enum has the same names in the same order
            let names: Vec<&str> = IconName::ALL.iter().map(|n| n.name()).collect();
            assert_eq!(names, source.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>());
            assert_eq!(path_data("no-such-icon"), None);
        }

        /// Rounded to a hundredth, to compare computed points with drawn ones.
        fn rounded(lines: Vec<Vec<[f32; 2]>>) -> Vec<Vec<[f32; 2]>> {
            let round = |v: f32| (v * 100.0).round() / 100.0;
            lines.into_iter().map(|l| l.into_iter().map(|[x, y]| [round(x), round(y)]).collect()).collect()
        }

        #[test]
        fn theme_icon_paths_give_the_lines_the_path_data_describes() {
            // Three bars of the menu
            let bars = [6.0, 12.0, 18.0].map(|y| vec![[4.0, y], [20.0, y]]);
            assert_eq!(outline("M4 6h16M4 12h16M4 18h16").unwrap(), bars);
            // Relative lines, and pairs after `m` that are lines
            assert_eq!(outline("M15 6l-6 6 6 6").unwrap(), [vec![[15.0, 6.0], [9.0, 12.0], [15.0, 18.0]]]);
            assert_eq!(outline("m1 1 2 0 0 2z").unwrap(), [vec![[1.0, 1.0], [3.0, 1.0], [3.0, 3.0], [1.0, 1.0]]]);
            // Numbers written without a separator
            assert_eq!(rounded(outline("M9 9l1-1.5-.5.25").unwrap()), [vec![[9.0, 9.0], [10.0, 7.5], [9.5, 7.75]]]);
            // A curve ends where the data says; `s` mirrors the control point
            let curve = outline("M0 0C0 4 4 4 4 0s4-4 4 0").unwrap();
            assert_eq!(curve.len(), 1);
            assert_eq!(curve[0].first(), Some(&[0.0, 0.0]));
            assert!(curve[0].contains(&[4.0, 0.0]));
            assert_eq!(curve[0].last(), Some(&[8.0, 0.0]));
            assert_eq!(rounded(curve)[0][8], [2.0, 3.0]);
        }

        #[test]
        fn theme_icon_arcs_follow_their_circle() {
            // `search`: a circle of radius 7 around (11, 11), then the handle
            let lines = outline(path_data("search").unwrap()).unwrap();
            assert_eq!(lines.len(), 2);
            assert!(lines[0].len() > 24);
            for [x, y] in &lines[0] {
                assert!(((x - 11.0).hypot(y - 11.0) - 7.0).abs() < 0.01, "({x}, {y})");
            }
            // The circle reaches all four sides, so both halves were drawn
            let reach = |f: fn(&[f32; 2]) -> f32| lines[0].iter().map(f).fold(f32::MIN, f32::max);
            assert!((reach(|p| p[0]) - 18.0).abs() < 0.05 && (reach(|p| -p[0]) + 4.0).abs() < 0.05);
            assert!((reach(|p| p[1]) - 18.0).abs() < 0.05 && (reach(|p| -p[1]) + 4.0).abs() < 0.05);
            assert_eq!(lines[1], [[21.0, 21.0], [16.0, 16.0]]);
        }

        #[test]
        fn theme_every_icon_draws_inside_its_grid() {
            // A wrong relative or arc conversion leaves the 24 unit box
            for name in IconName::ALL {
                let lines = outline(path_data(name.name()).unwrap()).unwrap();
                // Every icon draws something
                assert!(!lines.is_empty(), "{name:?}");
                for [x, y] in lines.into_iter().flatten() {
                    assert!((0.0..=24.0).contains(&x) && (0.0..=24.0).contains(&y), "{name:?} ({x}, {y})");
                }
            }
        }

        #[test]
        fn theme_damaged_path_data_is_refused() {
            // Missing numbers, unknown commands and a bad arc flag
            assert_eq!(outline(""), Some(Vec::new()));
            for bad in ["M1", "M1 1L", "Q1 1 2 2", "1 1", "M0 0A1 1 0 2 0 1 1", "M0 0 x"] {
                assert_eq!(outline(bad), None, "{bad}");
            }
        }

        #[test]
        fn theme_each_document_kind_has_the_v1_icon() {
            // `$SRC` icons/icon.tsx getKindIcon
            let wanted = [
                (DocumentKind::Sheet, IconName::Sheet),
                (DocumentKind::Pdf, IconName::Pdf),
                (DocumentKind::Vector, IconName::Vector),
                (DocumentKind::Design, IconName::Design),
                (DocumentKind::Slides, IconName::Slides),
                (DocumentKind::Word, IconName::File),
            ];
            // All six kinds
            for (kind, icon) in wanted {
                assert_eq!(kind_icon(kind), icon);
            }
        }

        /// The shapes painting one icon adds.
        fn painted(name: IconName) -> Vec<Shape> {
            // One headless frame with a fixed 40 point box
            let mut output = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
                let rect = Rect::from_min_size(Pos2::new(100.0, 100.0), Vec2::splat(40.0));
                paint(ui.painter(), rect, 24.0, Color32::RED, name);
            });
            output.textures_delta.clear();
            output.shapes.into_iter().map(|s| s.shape).filter(|s| !matches!(s, Shape::Noop)).collect()
        }

        #[test]
        fn theme_an_icon_is_drawn_centred_with_a_round_stroke() {
            // At size 24 one grid unit is one point; the glyph box is 108..132 inside the 40 point rect
            let shapes = painted(IconName::Minus);
            // A circle on each end is the round cap
            let caps: Vec<(Pos2, f32)> = shapes
                .iter()
                .filter_map(|s| match s {
                    Shape::Circle(c) => Some((c.center, c.radius)),
                    _ => None,
                })
                .collect();
            assert_eq!(caps, [(Pos2::new(113.0, 120.0), 0.75), (Pos2::new(127.0, 120.0), 0.75)]);
            // The stroke scales with the glyph: 1.5 grid units
            let strokes: Vec<f32> = shapes
                .iter()
                .filter_map(|s| match s {
                    Shape::Path(p) => Some(p.stroke.width),
                    _ => None,
                })
                .collect();
            assert_eq!(strokes, [1.5]);
        }

        #[test]
        fn theme_the_more_icon_is_three_filled_dots() {
            // Anything but a circle would be a stroked path
            let dots: Vec<(Pos2, f32, Color32)> = painted(IconName::More)
                .iter()
                .map(|s| match s {
                    Shape::Circle(c) => (c.center, c.radius, c.fill),
                    other => panic!("{other:?}"),
                })
                .collect();
            // Grid x 5, 12 and 19 on the middle line
            let at = |x: f32| (Pos2::new(108.0 + x, 120.0), 1.6, Color32::RED);
            assert_eq!(dots, [at(5.0), at(12.0), at(19.0)]);
        }
    }

    mod fonts {
        use eframe::egui::{self, FontData, FontFamily, FontId};
        use vd_ui_kit::fonts::{Faces, UiFontSource, bundled_inter, choose, definitions, medium};

        /// Faces told apart by their first bytes.
        fn faces(mark: &'static [u8]) -> Faces {
            Faces { regular: FontData::from_static(mark), medium: FontData::from_static(mark) }
        }

        /// The font file of a regular face.
        fn bytes(faces: &Faces) -> &[u8] {
            faces.regular.font.as_ref().as_ref()
        }

        #[test]
        fn theme_the_ui_font_is_installed_inter_then_the_system_font_then_the_bundled_inter() {
            // ARCHITECTURE SD9
            let (source, chosen) = choose(Some(faces(b"inter")), Some(faces(b"system")));
            assert_eq!((source, bytes(&chosen)), (UiFontSource::InstalledInter, &b"inter"[..]));
            let (source, chosen) = choose(None, Some(faces(b"system")));
            assert_eq!((source, bytes(&chosen)), (UiFontSource::System, &b"system"[..]));
            // With neither found, the bundled files (their sizes in the Inter 4.1 release)
            let (source, chosen) = choose(None, None);
            assert_eq!(source, UiFontSource::BundledInter);
            assert_eq!(bytes(&chosen).len(), 411_640);
            assert_eq!(chosen.medium.font.as_ref().as_ref().len(), 417_300);
        }

        #[test]
        fn theme_the_chosen_faces_come_first_and_egui_fonts_stay_as_fallbacks() {
            // Our face first in both families, the same fallbacks behind
            let fonts = definitions(bundled_inter());
            let regular = &fonts.families[&FontFamily::Proportional];
            let medium_family = &fonts.families[&medium()];
            // The two families
            assert_eq!(regular[0], "ui-400");
            assert_eq!(medium_family[0], "ui-500");
            assert!(regular.len() > 1);
            assert_eq!(medium_family[1..], regular[1..]);
        }

        #[test]
        fn theme_the_bundled_inter_draws_the_ui_text() {
            let context = egui::Context::default();
            context.set_fonts(definitions(bundled_inter()));
            let mut widths = Vec::new();
            let mut output = context.run_ui(egui::RawInput::default(), |ui| {
                for family in [FontFamily::Proportional, medium()] {
                    let font = FontId::new(13.0, family);
                    let galley = ui.painter().layout_no_wrap("View only".to_owned(), font, egui::Color32::BLACK);
                    widths.push(galley.size().x);
                }
            });
            // No renderer here, so the font texture is dropped on purpose
            output.textures_delta.clear();
            // Two faces, two widths: the medium family really is another font
            assert!(widths[0] > 40.0 && widths[1] > widths[0], "{widths:?}");
        }
    }
}
