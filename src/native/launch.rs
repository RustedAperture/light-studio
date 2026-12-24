use super::*;
use anyhow::{Context as _, Result, bail};
use renderer::Reuse;
use std::ffi::OsString;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    #[default]
    Editor,
    Benchmark,
    Profile(u32),
    Headless,
    Reuse,
    Transport,
    CameraCheck,
    Enhanced(bool),
    Routing,
    Matrix,
    Optix,
    Trace,
}

pub struct Launch {
    pub app: App,
    pub path: Option<PathBuf>,
    pub saved: Project,
    pub preset: Option<&'static str>,
    pub desk: Desk,
    pub is_ray_required: bool,
    pub mode: Mode,
    pub capture: Option<PathBuf>,
}

impl Launch {
    pub fn load(args: impl IntoIterator<Item = OsString>) -> Result<Self> {
        let mut args = args.into_iter();
        let mut path = None;
        let mut model = None;
        let mut pose = None;
        let mut workspace = None;
        let mut mask = None;
        let mut is_direct = false;
        let mut is_ray_required = false;
        let mut mode = Mode::Editor;
        let mut capture = None;
        let mut is_headless = false;
        let mut is_optix_check = false;
        let mut is_benchmark = false;
        let mut settings = worker::Settings::default();
        while let Some(flag) = args.next() {
            let mut value = || {
                args.next()
                    .filter(|v| !v.to_string_lossy().starts_with("--"))
                    .with_context(|| format!("Expected a value after {}", flag.to_string_lossy()))
            };
            let option = flag.to_str().context("Invalid command line option")?;
            if matches!(
                option,
                "--profile-still"
                    | "--reuse-check"
                    | "--transport-check"
                    | "--camera-check"
                    | "--enhanced-check"
                    | "--routing-check"
                    | "--matrix-check"
                    | "--trace-check"
            ) {
                anyhow::ensure!(
                    mode == Mode::Editor,
                    "Choose one renderer check or profile."
                );
            }
            match option {
                "--capture" => capture = Some(PathBuf::from(value()?)),
                "--headless" => is_headless = true,
                "--benchmark" => is_benchmark = true,
                "--camera-check" => mode = Mode::CameraCheck,
                "--transport-check" => mode = Mode::Transport,
                "--reuse-check" => mode = Mode::Reuse,
                "--matrix-check" => mode = Mode::Matrix,
                "--routing-check" => mode = Mode::Routing,
                "--enhanced-check" => mode = Mode::Enhanced(false),
                "--optix-check" => is_optix_check = true,
                "--trace-check" => {
                    anyhow::ensure!(
                        cfg!(feature = "optix-trace"),
                        "Rebuild with --features optix-trace"
                    );
                    mode = Mode::Trace;
                    is_ray_required = true;
                }
                "--profile-still" => {
                    mode = Mode::Profile(match value()?.to_str() {
                        Some("32") => 32,
                        Some("64") => 64,
                        _ => bail!("Choose --profile-still 32 or 64."),
                    })
                }
                "--project" => path = Some(PathBuf::from(value()?)),
                "--model" => {
                    model = Some(
                        value()?
                            .into_string()
                            .map_err(|_| anyhow::anyhow!("Invalid model name"))?,
                    )
                }
                "--workspace" => {
                    workspace = Some(
                        value()?
                            .into_string()
                            .map_err(|_| anyhow::anyhow!("Invalid workspace name"))?,
                    )
                }
                "--mask" => mask = Some(PathBuf::from(value()?)),
                "--direct" => is_direct = true,
                "--compute" => settings.is_hardware = false,
                "--ray-query" => is_ray_required = true,
                "--restir-pt" => settings.reuse = Reuse::Path,
                "--restir-bdpt" => settings.reuse = Reuse::Bidirectional,
                "--restir-pt-enhanced" => settings.reuse = Reuse::Enhanced,
                "--unified" => settings.reuse = Reuse::Unified,
                option => {
                    let Some(preset) = poses::PRESETS.iter().find(|(name, _)| {
                        option
                            .strip_prefix("--")
                            .is_some_and(|arg| name.eq_ignore_ascii_case(arg))
                    }) else {
                        bail!("Unknown editor option {option}.");
                    };
                    pose = Some(*preset);
                }
            }
        }
        anyhow::ensure!(
            !is_ray_required || settings.is_hardware,
            "Choose either --compute or --ray-query."
        );
        if is_benchmark {
            mode = match mode {
                Mode::Editor => Mode::Benchmark,
                Mode::Transport => Mode::Headless,
                Mode::Reuse => mode,
                _ => bail!("Choose a benchmark or a renderer check."),
            };
        }
        if is_optix_check {
            anyhow::ensure!(
                matches!(mode, Mode::Editor | Mode::Enhanced(_)),
                "Use --optix-check alone or with --enhanced-check."
            );
            mode = if matches!(mode, Mode::Enhanced(_)) {
                Mode::Enhanced(true)
            } else {
                Mode::Optix
            };
        }
        if is_headless {
            mode = match mode {
                Mode::Benchmark | Mode::Headless => Mode::Headless,
                Mode::Enhanced(_)
                | Mode::Routing
                | Mode::Matrix
                | Mode::Optix
                | Mode::Trace
                | Mode::Transport
                | Mode::CameraCheck => mode,
                _ => bail!("Use --headless with --benchmark or a renderer check."),
            };
        }
        anyhow::ensure!(
            capture.is_none() || mode == Mode::Editor,
            "Capture requires an editor workspace."
        );
        let mut app = if let Some(path) = path.as_deref() {
            App::load(Some(path)).map_err(anyhow::Error::msg)?
        } else {
            let mut app = App::new().map_err(anyhow::Error::msg)?;
            if let Some(label) = model {
                let (name, _) = app
                    .r
                    .models
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case(&label))
                    .with_context(|| format!("Unknown or unavailable model {label}."))?;
                app.s.figures[0] = Mannequin::new(name);
            }
            if let Some((name, apply)) = pose {
                let f = &mut app.s.figures[0];
                if let Some(rig) = app.r.rig_for(&f.model) {
                    apply(rig);
                    *f.pose_mut() = rig.pose();
                    f.constrain_ground(Some(rig));
                } else if name != "T-pose" {
                    bail!("{name} requires a mannequin");
                }
            }
            if capture.is_some() && pose.is_none_or(|(name, _)| name == "Wave") {
                app.s.is_study = true;
                app.editors[1] = Editor::study();
            }
            if is_direct {
                app.s.depth = 0;
            }
            app
        };
        app.settings = settings;
        app.follow_targets();
        let saved = Project::capture(&app);
        if let Some(mask) = mask {
            app.import_stencil(&mask).map_err(anyhow::Error::msg)?;
            app.tab = Tab::Lights;
        }
        let mut desk = Desk::load();
        if let Some(workspace) = workspace {
            match workspace.as_str() {
                "scene" | "environment" => app.tab = Tab::Scene,
                "build" => desk.enter_builder(&mut app),
                "pose" => {
                    app.tab = Tab::Scene;
                    desk.is_posing = true;
                }
                "lighting" => app.tab = Tab::Lights,
                "camera" => app.tab = Tab::Camera,
                "materials" => app.tab = Tab::Materials,
                "project" => desk.is_project_open = true,
                _ => bail!(
                    "Unknown workspace {workspace}. Choose scene, build, pose, lighting, camera, materials or project."
                ),
            }
        }
        if matches!(mode, Mode::Profile(_)) {
            anyhow::ensure!(
                path.is_some()
                    && app.s.samples == 128
                    && app.tab != Tab::Builder
                    && settings.reuse == Reuse::Off,
                "Still profiling requires --project with 128 samples, a fixed camera and Standard rendering."
            );
        }
        let preset = if path.is_some() {
            None
        } else {
            pose.map(|(name, _)| name)
        };
        Ok(Self {
            app,
            preset,
            path,
            saved,
            desk,
            is_ray_required,
            mode,
            capture,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opening_builder_keeps_the_project_camera_and_render_preferences() {
        let mut a = App::new().unwrap();
        a.s.camera.yaw = 1.2;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Evening study.lightstudy");
        Project::capture(&a).write(&path).unwrap();
        let start = Launch::load([
            "--project".into(),
            path.into_os_string(),
            "--workspace".into(),
            "build".into(),
            "--compute".into(),
            "--restir-pt".into(),
        ])
        .unwrap();
        assert_eq!(start.app.tab, Tab::Builder);
        assert!(start.app.s.camera.is_ortho);
        assert_eq!(start.desk.camera, Some(start.saved.scene.camera));
        assert!(!start.app.settings.is_hardware && start.app.settings.reuse == Reuse::Path);
    }
    #[test]
    fn pose_start_uses_the_requested_model_and_built_in_pose() {
        let start = Launch::load(
            [
                "--model",
                "bodykun",
                "--seated",
                "--workspace",
                "pose",
                "--direct",
            ]
            .map(OsString::from),
        )
        .unwrap();
        let f = &start.app.s.figures[0];
        assert_eq!(f.model, "BodyKun");
        assert_ne!(f.pose().angles, rig::Pose::default().angles);
        assert!(start.desk.is_posing);
        assert_eq!(start.preset, Some("Seated"));
        assert_eq!(start.app.s.depth, 0);
    }
    #[test]
    fn launch_selects_the_study_only_for_reference_captures() {
        for (flags, mode, count) in [
            (vec![], Mode::Editor, 0),
            (
                vec!["--capture", "study.png"],
                Mode::Editor,
                shapes::STUDY.len(),
            ),
            (vec!["--capture", "pose.png", "--seated"], Mode::Editor, 0),
            (vec!["--headless", "--matrix-check"], Mode::Matrix, 0),
            (vec!["--headless", "--routing-check"], Mode::Routing, 0),
            (vec!["--headless", "--benchmark"], Mode::Headless, 0),
            (vec!["--transport-check", "--benchmark"], Mode::Headless, 0),
            (
                vec!["--optix-check", "--enhanced-check"],
                Mode::Enhanced(true),
                0,
            ),
        ] {
            let launch = Launch::load(flags.into_iter().map(OsString::from)).unwrap();
            assert_eq!(launch.mode, mode);
            assert_eq!(launch.app.editor().shapes().len(), count);
        }
    }

    #[test]
    fn invalid_arguments_stop_before_opening_a_window() {
        for flags in [
            vec!["--project"],
            vec!["--model", "--direct"],
            vec!["--compute", "--ray-query"],
            vec!["--unknown"],
            vec!["--capture"],
            vec!["--profile-still", "31"],
            vec!["--headless"],
            vec!["--enhanced-check", "--benchmark"],
            vec!["--routing-check", "--enhanced-check"],
            vec!["--routing-check", "--matrix-check"],
            vec!["--profile-still", "32", "--benchmark"],
            vec!["--optix-check", "--reuse-check"],
            vec!["--benchmark", "--capture", "out.png"],
        ] {
            assert!(Launch::load(flags.into_iter().map(OsString::from)).is_err());
        }
    }
}
