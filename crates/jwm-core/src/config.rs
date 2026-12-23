//! Application configuration.
//!
//! Field names and semantics follow the `JWMultimedia.ConfigData` type
//! recovered from the original assembly (65 serialized fields), regrouped for
//! readability. The original persisted this as `config\config`; the rewrite
//! uses versioned JSON so it can be inspected and migrated.

use serde::{Deserialize, Serialize};

/// A colour in `#RRGGBB` form. The original used `System.Drawing.Color`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Color(pub String);

impl Color {
    pub const WHITE: &'static str = "#FFFFFF";
    pub const BLACK: &'static str = "#000000";

    pub fn hex(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// `#RRGGBB` -> `(r, g, b)`, falling back to white.
    pub fn rgb(&self) -> (u8, u8, u8) {
        let s = self.0.trim_start_matches('#');
        if s.len() == 6 {
            if let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&s[0..2], 16),
                u8::from_str_radix(&s[2..4], 16),
                u8::from_str_radix(&s[4..6], 16),
            ) {
                return (r, g, b);
            }
        }
        (255, 255, 255)
    }
}

impl Default for Color {
    fn default() -> Self {
        Self::hex(Self::WHITE)
    }
}

/// Countdown/clock overlay settings (`cCuentaAtrasData`, 35 fields).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CountdownDisplay {
    pub reloj_circulo_grosor: i32,
    pub reloj_circulo_marcas: i32,
    pub reloj_circulo_size: i32,
    pub reloj_circulo_pos_x: i32,
    pub reloj_circulo_pos_y: i32,
    pub reloj_circulo_color: Color,
    pub reloj_color_fondo: Color,
    pub reloj_color_normal: Color,
    pub reloj_color_aviso: Color,
    pub mostrar: i32,
    pub pantalla_x: i32,
    pub pantalla_y: i32,
    pub pantalla_w: i32,
    pub pantalla_h: i32,
    pub video: String,
    pub video_segundos: i32,
    pub imagen_fondo: String,
    pub posicion: i32,
    pub color_fondo: Color,
    pub opacidad: f64,
    pub minutos: i32,
    pub hora_mostrar: bool,
    pub hora_size: i32,
    pub hora_posicion: i32,
    pub hora_pos_x: i32,
    pub hora_pos_y: i32,
    pub hora_color_fuente: Color,
    pub hora_color_fondo: Color,
    pub crono_mostrar: bool,
    pub crono_size: i32,
    pub crono_color_fuente: Color,
    pub crono_color_fondo: Color,
    pub crono_posicion: i32,
    pub crono_pos_x: i32,
    pub crono_pos_y: i32,
}

impl Default for CountdownDisplay {
    fn default() -> Self {
        Self {
            reloj_circulo_grosor: 8,
            reloj_circulo_marcas: 60,
            reloj_circulo_size: 320,
            reloj_circulo_pos_x: 40,
            reloj_circulo_pos_y: 40,
            reloj_circulo_color: Color::hex("#7C5CFF"),
            reloj_color_fondo: Color::hex("#000000"),
            reloj_color_normal: Color::hex("#FFFFFF"),
            reloj_color_aviso: Color::hex("#FF5C7A"),
            mostrar: 1,
            pantalla_x: 0,
            pantalla_y: 0,
            pantalla_w: 1920,
            pantalla_h: 1080,
            video: String::new(),
            video_segundos: 0,
            imagen_fondo: String::new(),
            posicion: 0,
            color_fondo: Color::hex("#000000"),
            opacidad: 0.65,
            minutos: 5,
            hora_mostrar: true,
            hora_size: 48,
            hora_posicion: 0,
            hora_pos_x: 24,
            hora_pos_y: 24,
            hora_color_fuente: Color::hex("#FFFFFF"),
            hora_color_fondo: Color::hex("#000000"),
            crono_mostrar: true,
            crono_size: 64,
            crono_color_fuente: Color::hex("#FFFFFF"),
            crono_color_fondo: Color::hex("#101014"),
            crono_posicion: 0,
            crono_pos_x: 24,
            crono_pos_y: 96,
        }
    }
}

/// Bible projection settings (`cBibliaData`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct BibleConfig {
    pub mostrar: bool,
    pub imagen_fondo: String,
    pub ancho: i32,
    pub alto: i32,
    pub margen_superior: i32,
    pub margen_inferior: i32,
    pub margen_derecho: i32,
    pub margen_izquierdo: i32,
    pub mostrar_num_versiculos: bool,
    pub color_fondo: Color,
    pub cita_alineacion_h: i32,
    pub cita_posicion: i32,
    pub cita_font_name: String,
    pub cita_font_size: i32,
    pub texto_font_name: String,
    pub texto_font_size: i32,
    pub texto_color: Color,
    pub epub_path: String,
}

impl Default for BibleConfig {
    fn default() -> Self {
        Self {
            mostrar: false,
            imagen_fondo: String::new(),
            ancho: 1920,
            alto: 1080,
            margen_superior: 80,
            margen_inferior: 80,
            margen_derecho: 120,
            margen_izquierdo: 120,
            mostrar_num_versiculos: true,
            color_fondo: Color::hex("#000000"),
            cita_alineacion_h: 1,
            cita_posicion: 1,
            cita_font_name: "Segoe UI".into(),
            cita_font_size: 48,
            texto_font_name: "Segoe UI".into(),
            texto_font_size: 64,
            texto_color: Color::hex("#FFFFFF"),
            epub_path: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct TextTemplate {
    pub id: String,
    pub name: String,
    pub title: String,
    pub body: String,
    pub font_family: String,
    pub font_size: i32,
    pub color: String,
    pub align: String,
    pub background: String,
    pub background_image: String,
    pub bold: bool,
    pub italic: bool,
    pub auto_year: bool,
    pub show_title: bool,
    pub show_kicker: bool,
}

impl Default for TextTemplate {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            title: String::new(),
            body: String::new(),
            font_family: "Inter, system-ui, sans-serif".into(),
            font_size: 48,
            color: "#ffffff".into(),
            align: "center".into(),
            background: "#0b0b10".into(),
            background_image: String::new(),
            bold: false,
            italic: false,
            auto_year: false,
            show_title: false,
            show_kicker: false,
        }
    }
}

/// Root configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub schema_version: u32,

    // Tabs / panes visibility (ConfigData.Mostrar*)
    pub selection_tab: i32,
    pub mostrar_canciones: bool,
    pub mostrar_multimedia: bool,
    pub mostrar_navegador: bool,
    pub mostrar_mensaje: bool,
    pub mostrar_grabador: bool,
    pub limpiar_botones: bool,
    pub mostrar_musica: bool,
    pub mostrar_num_cancion: bool,
    pub mostrar_texto_anual: bool,
    pub mostrar_discurso_publico: bool,
    pub mostrar_texto: bool,
    pub mostrar_fondo_negro: bool,
    pub mostrar_duplicar_pantalla: bool,
    pub mostrar_crono: bool,
    pub crono_progresivo: bool,
    pub mostrar_desfase: bool,
    pub mostrar_grupos: bool,
    /// Seconds remaining at which the countdown enters alert mode.
    pub alerta_segundos: i32,
    /// Alert color (hex) used by the countdown.
    pub alerta_color: String,

    // Monitors (1-based screen indices in the original)
    pub monitor_multimedia: i32,
    pub monitor_crono: i32,
    /// Keep the multimedia output open and update it as media is selected.
    pub multimedia_always_on: bool,
    /// Show a text template on the output while nothing is projected.
    pub mostrar_texto_salida: bool,
    /// Template id used for the idle text.
    pub plantilla_salida: String,
    /// Keep the countdown output visible from startup.
    pub crono_always_on: bool,
    /// Mirror the multimedia projection on the countdown output, keeping a
    /// compact clock overlay.
    pub ver_multimedia_en_crono: bool,
    /// Which output is enabled when the system has exactly two monitors.
    pub salida_con_dos_monitores: String,
    /// Scale of the main interface in percent (`100` = normal).
    pub escala_interfaz: i32,
    /// Interface language (`es` Spanish by default, `en` English).
    pub idioma_interfaz: String,
    /// Replace the weekly meeting program and download its media whenever
    /// the saved week no longer covers today (every Monday), at startup and
    /// while the app stays open.
    pub actualizacion_semanal: bool,
    /// Unix timestamp of the last successful meeting sync.
    pub ultima_actualizacion_reunion: u64,

    // Overlay geometry
    pub porcentaje_reloj: i32,
    pub porcentaje_mensaje: i32,
    pub segundos_finales: i32,
    pub tipo_segundos_finales: i32,
    pub formato_hora: String,
    pub difuminado_imagen: bool,
    pub zoom_video_letras: i32,

    // Folders
    pub carpetas_automaticas: i32,
    pub borrado_carpetas: i32,
    pub carpeta_canciones: String,
    pub carpeta_musica: String,
    pub carpeta_multimedia: String,
    /// Optional folder for the weekly meeting media (images/videos). When
    /// empty, `<downloads>/JW Multimedia/Reunión` is used.
    pub carpeta_reunion: String,
    pub carpeta_jw_library_videos: String,
    pub carpeta_jw_library_audios: String,
    pub carpeta_grabacion: String,
    pub carpeta_descargas: String,
    pub mensajes_preconfigurados: String,

    // Ambient music
    pub iniciar_musica_auto: bool,
    pub detener_musica_auto: bool,
    pub volumen: i32,
    pub segundos_detener_musica: i32,

    // Downloads / media behaviour
    pub calidad_descarga_multimedia: String,
    /// Show audio-description variants in the jw.org download list.
    pub mostrar_audiodescripciones: bool,
    pub origen_descarga_multimedia: i32,
    pub multimedia_doble_click: bool,
    pub canciones_solo_audio: bool,

    // Local web server used by CRONOWEB
    pub crono_web: bool,
    pub crono_web_site: bool,
    pub crono_web_site_id: String,
    pub crono_web_site_pass: String,
    pub server_puerto: u16,
    /// Token expected by `/comandos/`. The shipped `Public/index.html` used
    /// the literal `2414`; it is configurable here.
    pub server_token: String,
    pub server_pass1: String,
    pub server_pass2: String,
    /// JW language code used for jw.org downloads (`S` Spanish, `E` English...).
    pub jw_language: String,

    // Zoom screen-share helpers
    pub zoom_send_key_abrir: bool,
    pub zoom_send_key_cerrar: bool,
    pub zoom_boton_zoom: bool,

    // Overlay palettes
    pub color_fuente1: Color,
    pub color_fuente2: Color,
    pub color_fuente3: Color,
    pub color_fondo1: Color,
    pub color_fondo2: Color,
    pub color_fondo3: Color,

    // Meeting schedule (list of `HH:MM` strings)
    pub horarios: Vec<String>,

    pub cuenta_atras: CountdownDisplay,
    pub biblia: BibleConfig,
    /// Editable slide templates for the Texto section.
    pub text_templates: Vec<TextTemplate>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: 2,
            selection_tab: 0,
            mostrar_canciones: true,
            mostrar_multimedia: true,
            mostrar_navegador: true,
            mostrar_mensaje: true,
            mostrar_grabador: true,
            limpiar_botones: false,
            mostrar_musica: true,
            mostrar_num_cancion: true,
            mostrar_texto_anual: false,
            mostrar_discurso_publico: false,
            mostrar_texto: true,
            mostrar_fondo_negro: false,
            mostrar_duplicar_pantalla: false,
            mostrar_crono: true,
            crono_progresivo: true,
            mostrar_desfase: true,
            mostrar_grupos: false,
            alerta_segundos: 60,
            alerta_color: "#ffb020".into(),
            monitor_multimedia: 1,
            monitor_crono: 1,
            multimedia_always_on: false,
            mostrar_texto_salida: false,
            plantilla_salida: "default-year".into(),
            crono_always_on: false,
            ver_multimedia_en_crono: false,
            salida_con_dos_monitores: "multimedia".into(),
            escala_interfaz: 100,
            idioma_interfaz: "es".into(),
            actualizacion_semanal: true,
            ultima_actualizacion_reunion: 0,
            porcentaje_reloj: 20,
            porcentaje_mensaje: 25,
            segundos_finales: 15,
            tipo_segundos_finales: 0,
            formato_hora: "HH:mm".into(),
            difuminado_imagen: false,
            zoom_video_letras: 0,
            carpetas_automaticas: 0,
            borrado_carpetas: 0,
            carpeta_canciones: String::new(),
            carpeta_musica: String::new(),
            carpeta_multimedia: String::new(),
            carpeta_reunion: String::new(),
            carpeta_jw_library_videos: String::new(),
            carpeta_jw_library_audios: String::new(),
            carpeta_grabacion: String::new(),
            carpeta_descargas: String::new(),
            mensajes_preconfigurados: String::new(),
            iniciar_musica_auto: false,
            detener_musica_auto: false,
            volumen: 80,
            segundos_detener_musica: 30,
            calidad_descarga_multimedia: "720p".into(),
            mostrar_audiodescripciones: false,
            origen_descarga_multimedia: 0,
            multimedia_doble_click: true,
            canciones_solo_audio: false,
            crono_web: true,
            crono_web_site: false,
            crono_web_site_id: String::new(),
            crono_web_site_pass: String::new(),
            server_puerto: 1914,
            server_token: "2414".into(),
            server_pass1: String::new(),
            server_pass2: String::new(),
            jw_language: "S".into(),
            zoom_send_key_abrir: false,
            zoom_send_key_cerrar: false,
            zoom_boton_zoom: false,
            color_fuente1: Color::hex("#FFFFFF"),
            color_fuente2: Color::hex("#FFD166"),
            color_fuente3: Color::hex("#7C5CFF"),
            color_fondo1: Color::hex("#000000"),
            color_fondo2: Color::hex("#101014"),
            color_fondo3: Color::hex("#1B1B22"),
            horarios: vec!["19:00".into()],
            cuenta_atras: CountdownDisplay::default(),
            biblia: BibleConfig::default(),
            text_templates: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_as_camel_case_json() {
        let cfg = Config::default();
        let json = serde_json::to_value(&cfg).unwrap();
        assert_eq!(json["serverPuerto"], 1914);
        assert_eq!(json["carpetaCanciones"], "");
        assert_eq!(json["cuentaAtras"]["cronoSize"], 64);
        assert_eq!(json["jwLanguage"], "S");
        assert_eq!(json["multimediaAlwaysOn"], false);
        assert_eq!(json["escalaInterfaz"], 100);
        assert_eq!(json["idiomaInterfaz"], "es");
        let back: Config = serde_json::from_value(json).unwrap();
        assert_eq!(back.server_token, "2414");
        assert_eq!(back.idioma_interfaz, "es");
    }

    #[test]
    fn colors_parse() {
        assert_eq!(Color::hex("#FF8000").rgb(), (255, 128, 0));
        assert_eq!(Color::hex("bad").rgb(), (255, 255, 255));
    }
}
