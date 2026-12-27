//! Configurations with the parameters powerlevel10k has, written for these
//! tests, and what nosh makes of them.

use super::*;
use nosh_config::section::piece::Side;
use nosh_config::section::shape::{Ends, Fill, Frame, Icons, Joint, Keep, Layout, Rows, Sign};
use nosh_config::section::{Mark, Piece::*};
use nosh_config::{Depth, Mode, Theme, Token};

fn import(text: &str) -> Import {
    map::map(&Old::read(text), &Config::default())
}

fn list(import: &Import, side: Side) -> Vec<Piece> {
    import
        .config
        .prompt
        .lists
        .get(side)
        .unwrap_or_default()
        .to_vec()
}

fn lost(import: &Import) -> Vec<&str> {
    import.lost.iter().map(|l| l.0.as_str()).collect()
}

/// One line, in the blues of a terminal.
const PLAIN: &str = "
typeset -g POWERLEVEL9K_LEFT_PROMPT_ELEMENTS=(os_icon dir vcs prompt_char)
typeset -g POWERLEVEL9K_RIGHT_PROMPT_ELEMENTS=(exegol_context)
typeset -g POWERLEVEL9K_BACKGROUND=
typeset -g POWERLEVEL9K_{LEFT,RIGHT}_SUBSEGMENT_SEPARATOR=' '
typeset -g POWERLEVEL9K_{LEFT,RIGHT}_SEGMENT_SEPARATOR=
typeset -g POWERLEVEL9K_PROMPT_ADD_NEWLINE=true
typeset -g POWERLEVEL9K_OS_ICON_FOREGROUND='#60a5fa'
typeset -g POWERLEVEL9K_DIR_FOREGROUND='#60a5fa'
typeset -g POWERLEVEL9K_VCS_MODIFIED_FOREGROUND='#a3c4f3'
typeset -g POWERLEVEL9K_PROMPT_CHAR_OK_{VIINS,VICMD}_FOREGROUND='#60a5fa'
typeset -g POWERLEVEL9K_PROMPT_CHAR_ERROR_{VIINS,VICMD}_FOREGROUND='#dbeafe'
typeset -g POWERLEVEL9K_SHORTEN_STRATEGY=truncate_to_unique
typeset -g POWERLEVEL9K_TRANSIENT_PROMPT=always
function prompt_exegol_context() { p10k segment -t \"${USER}@${DOMAIN}\" }
";

#[test]
fn a_line_in_blue() {
    let import = import(PLAIN);
    let prompt = &import.config.prompt;
    assert_eq!((prompt.layout, prompt.mark), (Layout::Classic, Mark::Logo));
    assert_eq!(list(&import, Side::Left), [Dir, Vpn, Git]);
    assert_eq!(list(&import, Side::Right), [Identity, Target]);
    assert_eq!((prompt.keep, prompt.spacing), (Keep::None, true));
    assert_eq!(import.config.look.accent.name(), "blue");
    assert_eq!(import.added, [Vpn, Target]);
    // The pale blue of what fails is not a color for errors.
    assert_eq!(lost(&import), ["PROMPT_CHAR_ERROR #dbeafe"]);
    let theme = Theme::new(&import.config, Mode::Dark, Depth::True);
    let color = |token| format!("{:?}", theme.palette.color(token));
    assert!(color(Token::Mine).contains("r: 96, g: 165, b: 250"));
}

/// Two lines, each piece over its color.
const FILLED: &str = "
typeset -g POWERLEVEL9K_LEFT_PROMPT_ELEMENTS=(
  dir
  vcs
  newline
  prompt_char
)
typeset -g POWERLEVEL9K_RIGHT_PROMPT_ELEMENTS=(status command_execution_time background_jobs
  virtualenv pyenv public_ip context time my_clock newline)
typeset -g POWERLEVEL9K_MULTILINE_FIRST_PROMPT_PREFIX='%242F╭─'
typeset -g POWERLEVEL9K_MULTILINE_FIRST_PROMPT_SUFFIX='%242F─╮'
typeset -g POWERLEVEL9K_MULTILINE_FIRST_PROMPT_GAP_CHAR='─'
typeset -g POWERLEVEL9K_LEFT_SEGMENT_SEPARATOR='\\uE0BC'
typeset -g POWERLEVEL9K_LEFT_PROMPT_LAST_SEGMENT_END_SYMBOL='▓▒░'
typeset -g POWERLEVEL9K_DIR_BACKGROUND=4
typeset -g POWERLEVEL9K_DIR_FOREGROUND=254
typeset -g POWERLEVEL9K_PROMPT_CHAR_OK_VIINS_FOREGROUND=76
typeset -g POWERLEVEL9K_PROMPT_CHAR_ERROR_VIINS_FOREGROUND=196
typeset -g POWERLEVEL9K_PROMPT_CHAR_OK_VIINS_CONTENT_EXPANSION='λ'
typeset -g POWERLEVEL9K_COMMAND_EXECUTION_TIME_THRESHOLD=5
typeset -g POWERLEVEL9K_COMMAND_EXECUTION_TIME_PRECISION=0
typeset -g POWERLEVEL9K_TIME_FORMAT='%D{%I:%M:%S %p}'
typeset -g POWERLEVEL9K_VIRTUALENV_SHOW_ON_COMMAND='python|pip'
typeset -g POWERLEVEL9K_TRANSIENT_PROMPT=same-dir
function prompt_my_clock() { p10k segment -t \"$(date)\" }
";

#[test]
fn two_lines_with_color_behind() {
    let import = import(FILLED);
    let prompt = &import.config.prompt;
    let shape = prompt.shape();
    assert_eq!((shape.rows, shape.fill), (Rows::Above, Fill::Solid));
    assert_eq!((shape.joint, shape.ends), (Joint::Slant, Ends::Fade));
    assert_eq!((shape.frame, shape.sign), (Frame::Both, Sign::Arrow));
    assert_eq!(shape.icons, Icons::Many);
    assert_eq!(list(&import, Side::Left), [Dir, Vpn, Git]);
    let right = list(&import, Side::Right);
    let want = [Result, Python, Machine, Time, Target];
    // `jobs` is there when nosh has it.
    assert!(
        right.iter().filter(|p| p.name() != "jobs").eq(&want),
        "{right:?}"
    );
    assert_eq!(
        (prompt.keep, prompt.spacing, prompt.slow),
        (Keep::Moved, false, 5)
    );
    assert_eq!(prompt.mark, Mark::None);
    let time = prompt.of(Time).unwrap();
    assert_eq!(
        (time.get("hours"), time.get("seconds")),
        (Some("12"), Some("true"))
    );
    let python = prompt.of(Python).unwrap();
    assert_eq!(python.list("with"), Some(vec!["python", "pip"]));
    assert_eq!(lost(&import), ["public_ip", "my_clock", "prompt_char λ"]);
    let own = &import.config.look.palettes;
    assert_eq!(own["p10k.dark.mine"], "#5fd700");
    assert_eq!(own["p10k.dark.error"], "#ff0000");
    // That green cannot be read over white.
    assert!(!own.contains_key("p10k.light.mine"));
    assert!(!own.keys().any(|key| key.ends_with("accent")));
    // The folder has the blue of the terminal, and the sign has not.
    assert_eq!(prompt.of(Dir).unwrap().get("color"), Some("4"));
}

#[test]
fn how_the_folder_is_cut() {
    let cut = |more: &str| import(&format!("{PLAIN}{more}"));
    let quiet = cut("");
    assert!(!lost(&quiet).contains(&"SHORTEN_STRATEGY"));
    let last = cut("POWERLEVEL9K_SHORTEN_STRATEGY=truncate_to_last\n");
    let has = nosh_prompt::piece::kind(Dir)
        .options
        .iter()
        .any(|o| o.name == "cut");
    let own = last.config.prompt.of(Dir).and_then(|own| own.get("cut"));
    // Kept if the folder knows how, and said if it does not.
    assert_eq!(own, has.then_some("last"));
    assert_eq!(lost(&last).contains(&"SHORTEN_STRATEGY"), !has);
}

#[test]
fn what_is_written_is_what_was_understood() {
    for text in [PLAIN, FILLED] {
        let import = import(text);
        let written = settings(&import.config);
        let file = File::of(Path::new("/nowhere/config.toml"), &written).unwrap();
        assert_eq!(file.problems(), [], "{written}");
        assert_eq!(nosh_prompt::piece::check(&file), [], "{written}");
        assert_eq!(file.config(), &import.config, "{written}");
    }
}

#[test]
fn the_rest_of_the_settings_stay() {
    let base = "commands = \"soft\"\nlayout = \"islands\"\ntheme = \"light\"\n";
    let base = File::of(Path::new("/nowhere/config.toml"), base).unwrap();
    let import = map::map(&Old::read(PLAIN), base.config());
    assert_eq!(import.config.line, base.config().line);
    assert_eq!(import.config.look.theme, base.config().look.theme);
    assert_eq!(import.config.prompt.layout, Layout::Classic);
}

#[test]
fn it_is_told_in_both_languages() {
    let import = import(FILLED);
    let spanish = report(&import, Lang::Es);
    assert!(spanish.contains("Entendido\n"), "{spanish}");
    assert!(spanish.contains("Sin equivalente\n"), "{spanish}");
    assert!(spanish.contains("hay que salir a la red"), "{spanish}");
    assert!(spanish.contains("layout = "), "{spanish}");
    let english = report(&import, Lang::En);
    assert!(english.contains("Nothing like it\n"), "{english}");
    assert!(!english.contains("Entendido"), "{english}");
}

#[test]
fn every_segment_has_one_place() {
    let mut names: Vec<&str> = map::hoped().collect();
    names.sort_unstable();
    names.dedup();
    let there = |name: &&str| Piece::named(name).is_some();
    assert!(names.iter().filter(|n| there(n)).count() >= 9, "{names:?}");
}
