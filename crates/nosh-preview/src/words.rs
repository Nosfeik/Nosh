//! Every word the configurators show: Spanish, or English with
//! `NOSH_LANG=en`.

use nosh_spec::Lang;

const WORDS: &[(&str, &str)] = &[
    ("Forma", "Shape"),
    ("Color", "Color"),
    ("Pasado", "Past"),
    ("Nada", "None"),
    ("Marca", "Mark"),
    ("Aire", "Spacing"),
    ("Tema", "Theme"),
    ("Sistema", "System"),
    ("Oscuro", "Dark"),
    ("Claro", "Light"),
    ("Acento", "Accent"),
    ("Mío", "Mine"),
    ("Error", "Error"),
    ("Resultado", "Result"),
    ("Máquina", "Machine"),
    ("Carpeta", "Folder"),
    ("Git", "Git"),
    ("VPN", "VPN"),
    ("Target", "Target"),
    ("nosbar", "nosbar"),
    ("fondo", "wallpaper"),
    ("mono", "mono"),
    ("azul", "blue"),
    ("turquesa", "teal"),
    ("verde", "green"),
    ("amarillo", "yellow"),
    ("naranja", "orange"),
    ("rojo", "red"),
    ("rosa", "pink"),
    ("morado", "purple"),
    ("pizarra", "slate"),
    ("espacio", "space"),
    ("enter", "enter"),
    ("shift", "shift"),
];

/// A word in the language in force. One that is not in the table stays.
pub fn say(spanish: &'static str) -> &'static str {
    if Lang::chosen() == Lang::Es {
        return spanish;
    }
    WORDS
        .iter()
        .find(|w| w.0 == spanish)
        .map_or(spanish, |w| w.1)
}
