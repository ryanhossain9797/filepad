use x11rb::protocol::xproto::ConnectionExt;

pub fn without_dpi() -> bool {
    let set = |value: Option<std::ffi::OsString>| value.is_some_and(|value| !value.is_empty());
    if set(super::var_os("WAYLAND_DISPLAY")) || !set(super::var_os("DISPLAY")) {
        return false;
    }
    dpi_published() == Some(false)
}

fn dpi_published() -> Option<bool> {
    let (conn, screen) = x11rb::rust_connection::RustConnection::connect(None).ok()?;
    let name = format!("_XSETTINGS_S{screen}");
    let atom = conn
        .intern_atom(false, name.as_bytes())
        .ok()?
        .reply()
        .ok()?
        .atom;
    if conn.get_selection_owner(atom).ok()?.reply().ok()?.owner != x11rb::NONE {
        return Some(true);
    }
    let resources = x11rb::resource_manager::new_from_default(&conn).ok()?;
    Some(resources.get_string("Xft.dpi", "").is_some())
}
