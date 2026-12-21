//! Return visits use a patch of explicitly changed fields. Saved credentials
//! and station-specific endpoints never have to be read into the terminal.
use crate::app::{App, FKind, Field};

pub(crate) fn valid_frequencies(value: &str) -> bool {
    value.split(' ').filter(|v| !v.is_empty()).all(|v| {
        v.chars().all(|c| c.is_ascii_digit() || c == '.')
            && v.parse::<f64>().is_ok_and(|n| n.is_finite() && n > 0.0)
    })
}

impl App {
    pub(crate) fn edit_saved_client(&mut self, id: &str) {
        if id == "xng" {
            self.do_action(crate::app::Action::Reconfigure);
            return;
        }
        let mut fields = vec![Field::header(&format!("Edit {id} · blank keeps saved"))];
        if let Some(app) = self.app(id) {
            for cf in &app.fields {
                let field = format!("app.{id}.{}", cf.key);
                let mut choices = vec![(String::new(), "Keep saved".into())];
                if cf.kind == "select" {
                    choices.extend(cf.options.iter().map(|o| (o.clone(), o.clone())));
                }
                if cf.kind == "sdr" {
                    choices.extend(
                        self.det
                            .sdrs
                            .iter()
                            .enumerate()
                            .filter(|(_, s)| {
                                app.sdr_types.contains(&s.kind)
                                    && (s.busy.is_empty() || s.busy == id)
                            })
                            .map(|(i, s)| (self.sdr_key(i), format!("{} {}", s.name, s.serial))),
                    );
                }
                let help = format!("Leave blank to keep the saved setting. {}", cf.help);
                fields.push(if matches!(cf.kind.as_str(), "select" | "sdr") {
                    Field::choice(&field, &cf.label, "", choices, &cf.help)
                } else {
                    Field::text(&field, &cf.label, "", &help, false)
                });
            }
            if id == "ais-catcher"
                || (id == "ultrafeeder" && self.det.app_how.get(id).is_some_and(|v| v == "docker"))
            {
                fields.push(Field::header("Feed destinations"));
                fields.push(Field::choice("routes", "Managed routes", "keep",
                    [("keep", "Keep saved"), ("replace", "Replace list"), ("clear", "Remove all")].into_iter()
                        .map(|(v, l)| (v.to_owned(), l.to_owned())).collect(),
                    "Replace sets the entire list of destinations. Include every feed you want to keep. Remove all clears these routes only."));
                crate::feeds::profile_fields(id, &mut fields);
            }
        } else {
            fields.push(Field::text(
                "dec.station",
                "Station ident",
                "",
                "Leave blank to keep the existing station name.",
                false,
            ));
            fields.push(Field::text("dec.freq", "Frequencies", "", "Use the decoder's usual units, separated by spaces. Leave blank to keep the saved channels.", false));
            fields.push(Field::text(
                "dec.device",
                "RTL-SDR serial",
                "",
                "Leave blank to keep the saved RTL-SDR. For 4.x profiles missing a device, enter the receiver's serial.",
                false,
            ));
            fields.push(Field::choice(
                "dec.service",
                "Start decoder",
                "",
                vec![
                    ("".into(), "Keep saved".into()),
                    ("yes".into(), "Start service".into()),
                    ("no".into(), "Manual start".into()),
                ],
                "Manual start prepares files only. A running service stays up. Older 4.x profiles may need the RTL-SDR serial.",
            ));
        }
        if fields.len() < 2 {
            self.message = "No editable settings for this client. Press U to update.".into();
            return;
        }
        for (id, label) in [("preview", "Preview plan"), ("install", "Apply changes")] {
            fields.push(Field {
                id: id.into(),
                label: label.into(),
                value: String::new(),
                kind: FKind::Button,
                help: "Only edited fields will change.".into(),
                required: false,
            });
        }
        self.editing_profile = Some(id.into());
        self.resume_fields = std::mem::replace(&mut self.fields, fields);
        self.fcur = 1;
        self.fscroll = 0;
        self.review_offset = 0;
        self.screen = crate::app::Screen::Config;
    }

    pub(crate) fn profile_args(&self, id: &str) -> Result<Vec<String>, (usize, String)> {
        let mut args: Vec<String> = ["-y", "--no-report", "reconfigure", id]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let prefix = format!("app.{id}.");
        for (i, field) in self.fields.iter().enumerate() {
            let value = field.value.trim();
            if value.is_empty() {
                continue;
            }
            let flag = match field.id.as_str() {
                "dec.freq" => {
                    if !valid_frequencies(value) {
                        return Err((i, "Use positive frequencies separated by spaces.".into()));
                    }
                    "--freq"
                }
                "dec.service" => {
                    args.push(
                        if value == "yes" {
                            "--service"
                        } else {
                            "--no-service"
                        }
                        .into(),
                    );
                    continue;
                }
                "dec.device" => "--device",
                "dec.station" => "--station-id",
                _ => {
                    if let Some(key) = field.id.strip_prefix(&prefix) {
                        args.extend(["--set".into(), format!("{id}.{key}={value}")]);
                    }
                    continue;
                }
            };
            args.extend([flag.into(), value.to_owned()]);
        }
        match self.value("routes").as_str() {
            "replace" => crate::feeds::replace_routes(self, id, &mut args)?,
            "clear" => args.extend(["--feeds".into(), "none".into()]),
            _ => {}
        }
        if args.len() == 4 {
            return Err((1, "Change a setting, or press Esc then U to update.".into()));
        }
        Ok(args)
    }

    // Hide inactive and untouched advanced options, without losing edits when
    // the user changes a selection and then changes it back.
    pub(crate) fn field_visible(&self, f: &Field) -> bool {
        let id = f.id.as_str();
        if f.kind == FKind::Header {
            return true;
        }
        if self.editing_profile.is_some() {
            return !id.starts_with("feed.") || self.value("routes") == "replace";
        }
        if id.starts_with("device.") {
            return self.value("dec.sdr") == "rtlsdr";
        }
        if let Some(app_key) = id.strip_prefix("app.") {
            let Some((app, key)) = app_key.split_once('.') else {
                return true;
            };
            let run = self.value(&format!("app.{app}.RUN"));
            if run == "manual" && key != "RUN" {
                return false;
            }
            if key == "STATION" && run == "local" {
                return false;
            }
            if app == "hfdl-observer" {
                if key != "SOURCE" && self.value("app.hfdl-observer.SOURCE") == "passive" {
                    return false;
                }
                if key == "STATION" && self.value("app.hfdl-observer.AIRFRAMES") != "true" {
                    return false;
                }
            }
            if self.advanced || f.required {
                return true;
            }
            let Some(cf) = self
                .app(app)
                .and_then(|a| a.fields.iter().find(|c| c.key == key))
            else {
                return true;
            };
            if f.value != crate::app::field_default(cf) {
                return true;
            }
            return !matches!(
                key,
                "DB_SAVE_DAYS"
                    | "DB_SAVEALL"
                    | "MIN_LOG_LEVEL"
                    | "ADSB_URL"
                    | "ACARS_CONNECTIONS"
                    | "VDLM_CONNECTIONS"
                    | "HFDL_CONNECTIONS"
                    | "BEASTPORT"
                    | "MQTT_PORT"
                    | "MQTT_TOPIC"
                    | "MQTT_TLS"
                    | "UDP_PORT"
                    | "READSB_GAIN"
                    | "RTLSDRAIRBAND_GAIN"
            );
        }
        true
    }

    pub(crate) fn visible_rows(&self) -> Vec<usize> {
        let mut rows = Vec::new();
        let mut header = None;
        for (i, f) in self.fields.iter().enumerate() {
            if f.kind == FKind::Header {
                header = Some(i);
            } else if self.field_visible(f) {
                if let Some(i) = header.take() {
                    rows.push(i);
                }
                rows.push(i);
            }
        }
        rows
    }
}
