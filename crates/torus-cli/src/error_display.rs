use anyhow::Error;

pub fn print_error(error: &Error) {
    if let Some(embedded) = error.downcast_ref::<torus_core::TorusError>() {
        eprintln!("error: {embedded}");
    } else {
        eprintln!("error: {error:#}");
    }
}
