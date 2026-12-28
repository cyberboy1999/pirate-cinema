use std::ffi::OsStr;

const XWAYLAND_FLAG: &str = "--xwayland";
const WAYLAND_NO_DMABUF_FLAG: &str = "--wayland-no-dmabuf";
const CONFLICT_ERROR: &str = "Флаги --xwayland и --wayland-no-dmabuf взаимоисключающие";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RendererMode {
    XWayland,
    WaylandNoDmabuf,
}

impl RendererMode {
    fn environment(self) -> [(&'static str, &'static str); 2] {
        match self {
            Self::XWayland => [
                ("GDK_BACKEND", "x11"),
                ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
            ],
            Self::WaylandNoDmabuf => [
                ("GDK_BACKEND", "wayland"),
                ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
            ],
        }
    }
}

fn parse_args(
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> Result<Option<RendererMode>, &'static str> {
    let mut selected = None;
    for argument in args {
        let argument = argument.as_ref();
        let mode = if argument == OsStr::new(XWAYLAND_FLAG) {
            Some(RendererMode::XWayland)
        } else if argument == OsStr::new(WAYLAND_NO_DMABUF_FLAG) {
            Some(RendererMode::WaylandNoDmabuf)
        } else {
            None
        };
        let Some(mode) = mode else {
            continue;
        };
        if selected.is_some_and(|selected| selected != mode) {
            return Err(CONFLICT_ERROR);
        }
        selected = Some(mode);
    }
    Ok(selected)
}

pub(super) fn apply_from_args(
    args: impl IntoIterator<Item = impl AsRef<OsStr>>,
) -> Result<(), &'static str> {
    let Some(mode) = parse_args(args)? else {
        return Ok(());
    };
    for (name, value) in mode.environment() {
        std::env::set_var(name, value);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const XWAYLAND_ENV: [(&str, &str); 2] = [
        ("GDK_BACKEND", "x11"),
        ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
    ];
    const WAYLAND_NO_DMABUF_ENV: [(&str, &str); 2] = [
        ("GDK_BACKEND", "wayland"),
        ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
    ];

    fn environment(
        args: &[&str],
    ) -> Result<Option<[(&'static str, &'static str); 2]>, &'static str> {
        parse_args(args.iter().copied()).map(|mode| mode.map(RendererMode::environment))
    }

    #[test]
    fn default_does_not_select_a_renderer() {
        assert_eq!(environment(&[]), Ok(None));
    }

    #[test]
    fn xwayland_selects_x11_and_disables_dmabuf() {
        assert_eq!(environment(&[XWAYLAND_FLAG]), Ok(Some(XWAYLAND_ENV)));
    }

    #[test]
    fn wayland_no_dmabuf_selects_wayland_and_disables_dmabuf() {
        assert_eq!(
            environment(&[WAYLAND_NO_DMABUF_FLAG]),
            Ok(Some(WAYLAND_NO_DMABUF_ENV))
        );
    }

    #[test]
    fn conflicting_flags_are_rejected() {
        for args in [
            [XWAYLAND_FLAG, WAYLAND_NO_DMABUF_FLAG],
            [WAYLAND_NO_DMABUF_FLAG, XWAYLAND_FLAG],
        ] {
            assert_eq!(parse_args(args), Err(CONFLICT_ERROR));
        }
    }

    #[test]
    fn unrelated_arguments_and_magnets_are_ignored() {
        let magnet = "magnet:?xt=urn:btih:0123456789abcdef";
        assert_eq!(environment(&["--other", magnet, "--xwayland=1"]), Ok(None));
        assert_eq!(
            environment(&[magnet, XWAYLAND_FLAG]),
            Ok(Some(XWAYLAND_ENV))
        );
    }

    #[test]
    fn repeated_same_flag_is_idempotent() {
        assert_eq!(
            environment(&[XWAYLAND_FLAG, XWAYLAND_FLAG]),
            Ok(Some(XWAYLAND_ENV))
        );
        assert_eq!(
            environment(&[WAYLAND_NO_DMABUF_FLAG, WAYLAND_NO_DMABUF_FLAG]),
            Ok(Some(WAYLAND_NO_DMABUF_ENV))
        );
    }
}
