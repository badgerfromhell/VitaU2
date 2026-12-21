use gizmo_nfs::Grp;

/// True when a part belongs to the wheel/brake assembly and should
/// not yet be positioned using our ordinary body-part placement.
///
/// Wheels and brakes need their own mount-point logic later.
pub fn is_wheel_attached(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();

    upper.contains("WHEE")
        || upper.contains("TIRE")
        || upper.contains("RIM")
        || upper.contains("FRONT_BRAKE")
        || upper.contains("REAR_BRAKE")
}

/// Parts that our current body renderer should skip entirely.
pub fn skip_body_part(name: &str) -> bool {
    let group = gizmo_nfs::group_of(name);

    group == Grp::Skip
        || group == Grp::Wheel
        || is_wheel_attached(name)
}
