// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions for the computer, the installer and what is installed.

use pascal_script::vm::{self, Value};
use setup_format::model::VersionRange;
use setup_win::{
    Code,
    registry::{Access, Key, Type},
    shell,
    system::{self, Architecture},
};

use super::call::{Answer, Call, DONE, Function, answer};
use crate::{
    Result,
    app::{App, Cx},
    conditions::{Fit, fits},
    delphi, dotnet,
    install::key_name,
    path,
};

const CREATE_FOLDER: i32 = 0x8000;
const CODE_DATA: &str = "Inno Setup CodeFile: ";

impl App {
    /// The parameters that the script sees, without the program.
    fn script_parameters(&self) -> &[String] {
        match self.is_uninstaller {
            true => &self.uninstaller_parameters,
            false => &self.parameters.for_scripts,
        }
    }
}

impl Cx<'_> {
    fn previous_data(&mut self, name: &str) -> Result<Option<String>> {
        let app_id = self.setup.header.app_id.clone();
        let app_id = match self.is_uninstaller {
            true => app_id,
            false => self.expand(&app_id)?,
        };
        if app_id.is_empty() {
            return Ok(None);
        }
        let (view, root) = (self.default_view(), self.install_root());
        let key = Key::open(view, root, &key_name(&app_id), Access::Read).ok();
        Ok(key.and_then(|key| key.string(&format!("{CODE_DATA}{name}"))))
    }

    fn folder(&mut self, number: i32, creates: bool) -> String {
        let flag = if creates { CREATE_FOLDER } else { 0 };
        // Asking for a folder to be created fails for the root of a drive, and then goes on failing.
        let path = match creates {
            true => shell::folder_path(number & !CREATE_FOLDER)
                .or_else(|_| shell::folder_path(number | flag)),
            false => shell::folder_path(number),
        };
        match path {
            Ok(path) => {
                path::remove_backslash_unless_root(&path::expand_or_empty(&path)).to_owned()
            }
            Err(code) => {
                self.log(format!(
                    "Warning: SHGetFolderPath failed with code 0x{code:08X} on folder 0x{:04X}",
                    number | flag
                ));
                String::new()
            }
        }
    }
}

fn parameter(call: &mut Call<'_>) -> Answer {
    answer(match usize::try_from(call.int(0)) {
        Ok(0) => call.self_exe.clone(),
        Ok(index) => call
            .script_parameters()
            .get(index - 1)
            .cloned()
            .unwrap_or_default(),
        Err(_) => String::new(),
    })
}

fn set_previous_data(call: &mut Call<'_>) -> Answer {
    let text = call.text(2);
    if text.is_empty() {
        return answer(true);
    }
    let name = format!("{CODE_DATA}{}", call.text(1));
    let result = Key::with_raw(call.number(0) as usize as isize, |key| {
        key.set_string(&name, Type::STRING, &text)
    });
    answer(result.is_ok())
}

fn fits_versions(call: &mut Call<'_>) -> Answer {
    // The original registers the function with this name.
    let invalid =
        |call: &Call<'_>, what: &str| call.internal_error(format!("INSTALLONTHISVERSION: {what}"));
    let min = iss::version::VersionData::parse(&call.text(0))
        .ok_or_else(|| invalid(call, "Invalid MinVersion string"))?;
    let only_below = iss::version::VersionData::parse(&call.text(1))
        .ok_or_else(|| invalid(call, "Invalid OnlyBelowVersion string"))?;
    let range = VersionRange { min, only_below };
    answer(fits(call.system.version, &range) == Fit::Yes)
}

fn is_architecture(call: &mut Call<'_>) -> Answer {
    let name = call.name[2..].to_ascii_lowercase();
    answer(call.is_architecture(&name)?)
}

fn architecture(number: i32) -> Architecture {
    match number {
        1 => Architecture::X86,
        2 => Architecture::X64,
        3 => Architecture::Arm32,
        4 => Architecture::Arm64,
        _ => Architecture::Unknown,
    }
}

fn random(call: &mut Call<'_>) -> Answer {
    let range = call.number(0);
    let number =
        system::random_below(range).map_err(|code| call.windows_error("BCryptGenRandom", code))?;
    answer(number as i32)
}

fn windows_version(call: &mut Call<'_>) -> Answer {
    let version = call.system.version;
    call.set(
        0,
        Value::record(vec![
            version.major.into(),
            version.minor.into(),
            version.build.into(),
            (version.service_pack >> 8).into(),
            (version.service_pack & 0xff).into(),
            true.into(),
            version.product_type.into(),
            version.suite.into(),
        ]),
    );
    DONE
}

fn is_dark_mode(app: &App) -> bool {
    use setup_format::model::DarkStyle;
    if system::has_high_contrast() || app.parameters.no_style {
        return false;
    }
    match app.setup.header.wizard_dark_style {
        DarkStyle::Dark => true,
        DarkStyle::Dynamic => system::is_dark(),
        _ => false,
    }
}

fn is_product_installed(call: &mut Call<'_>) -> Answer {
    let bad_format = Code(11);
    let version = setup_win::installer::related_product_version(&call.text(0))
        .and_then(|version| match version {
            None => Ok(None),
            Some(version) => delphi::parse_version(&version).map(Some).ok_or(bad_format),
        })
        .map_err(|code| vm::Error::exception(code.describe()))?;
    answer(version.is_some_and(|version| version >= call.long(1) as u64))
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("getenv", |c| {
        let value = std::env::var_os(c.text(0)).unwrap_or_default();
        answer(value.to_string_lossy().into_owned())
    }),
    ("getcmdtail", |_| answer(crate::setup::command_tail())),
    ("paramcount", |c| answer(c.script_parameters().len() as i32)),
    ("paramstr", parameter),
    ("getwindir", |c| answer(c.system.windows.as_str())),
    ("getsystemdir", |c| answer(c.system.system32.as_str())),
    ("getsyswow64dir", |c| answer(c.system.sys_wow64.as_str())),
    ("getsysnativedir", |c| answer(c.system.sys_native.as_str())),
    ("gettempdir", |_| {
        answer(path::add_backslash(&setup_win::temp::directory()))
    }),
    ("usingwinnt", |_| answer(true)),
    ("isadmin", |c| answer(c.system.is_admin)),
    ("isadminloggedon", |c| answer(c.system.is_admin)),
    ("isadmininstallmode", |c| answer(c.is_admin_install_mode)),
    ("fontexists", |c| answer(system::font_exists(&c.text(0)))),
    ("getuilanguage", |_| answer(system::ui_language())),
    (
        "highcontrastactive",
        |_| answer(system::has_high_contrast()),
    ),
    ("checkformutexes", |c| {
        answer(crate::files::any_mutex_exists(&c.text(0)))
    }),
    ("createmutex", |c| {
        setup_win::process::create_mutex(&c.text(0));
        DONE
    }),
    ("getcomputernamestring", |_| answer(system::computer_name())),
    ("getusernamestring", |_| answer(system::user_name())),
    ("makependingfilerenameoperationschecksum", |_| {
        let digest = crate::setup::pending_renames();
        answer(
            digest
                .iter()
                .fold(String::new(), |text, byte| text + &format!("{byte:02x}")),
        )
    }),
    ("activelanguage", |c| answer(c.language_name())),
    ("expandconstant", |c| {
        let text = c.text(0);
        answer(c.expand(&text)?)
    }),
    ("expandconstantex", |c| {
        let (text, name, value) = (c.text(0), c.text(1), c.text(2));
        answer(c.expand_with(&text, &[(&name, &value)])?)
    }),
    ("getshellfolderbycsidl", |c| {
        let (number, creates) = (c.int(0), c.flag(1));
        answer(c.folder(number, creates))
    }),
    ("installonthisversion", fits_versions),
    ("getwindowsversion", |c| {
        let version = c.system.version;
        answer(version.major << 24 | version.minor << 16 | version.build)
    }),
    ("getwindowsversionstring", |c| {
        let version = c.system.version;
        answer(format!(
            "{}.{:02}.{}",
            version.major, version.minor, version.build
        ))
    }),
    ("getwindowsversionex", windows_version),
    ("iswin64", |_| answer(true)),
    ("is64bitinstallmode", |c| answer(c.is_64bit_install_mode)),
    ("iswindark", |_| answer(system::is_dark())),
    ("isdarkinstallmode", |c| answer(is_dark_mode(&c.cx))),
    ("processorarchitecture", |c| {
        answer(match c.system.machine.processor {
            Architecture::Unknown => 0,
            Architecture::X86 => 1,
            Architecture::X64 => 2,
            Architecture::Arm32 => 3,
            Architecture::Arm64 => 4,
        })
    }),
    ("isarm32compatible", is_architecture),
    ("isarm64", is_architecture),
    ("isx64", is_architecture),
    ("isx64os", is_architecture),
    ("isx64compatible", is_architecture),
    ("isx86", is_architecture),
    ("isx86os", is_architecture),
    ("isx86compatible", is_architecture),
    ("iscurrentprocess64bit", |_| {
        answer(cfg!(target_pointer_width = "64"))
    }),
    ("rmsessionstarted", |c| answer(c.has_session())),
    ("registerextracloseapplicationsresource", |c| {
        let file = c.text(0);
        answer(c.register_extra_file(&file)?)
    }),
    ("random", random),
    ("get8087cw", |_| answer(system::x87_control_word())),
    ("set8087cw", |c| {
        system::set_x87_control_word(c.number(0) as u16);
        DONE
    }),
    ("getcurrentdir", |_| {
        let directory = std::env::current_dir().unwrap_or_default();
        answer(directory.to_string_lossy().into_owned())
    }),
    ("setcurrentdir", |c| {
        answer(std::env::set_current_dir(c.text(0)).is_ok())
    }),
    ("syserrormessage", |c| answer(Code(c.number(0)).describe())),
    ("isuninstaller", |c| answer(c.is_uninstaller)),
    ("getpreviousdata", |c| {
        let name = c.text(0);
        answer(c.previous_data(&name)?.unwrap_or_else(|| c.text(1)))
    }),
    ("setpreviousdata", set_previous_data),
    ("isdotnetinstalled", |c| {
        let view = c.default_view();
        answer(dotnet::is_installed(view, c.int(0), c.number(1)))
    }),
    ("isdotnetruntimeinstalled", |c| {
        let (runtime, version) = (c.text(0), c.long(1) as u64);
        let architecture = architecture(c.int(2));
        answer(c.is_dotnet_runtime_installed(&runtime, version, architecture)?)
    }),
    ("ismsiproductinstalled", is_product_installed),
    // There is no debugger for these installers.
    ("debugging", |_| answer(false)),
    ("terminated", |_| answer(false)),
];
