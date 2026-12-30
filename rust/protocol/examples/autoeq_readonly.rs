use fiio_control_rs::autoeq::{self, AutoEqRequest};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let r = autoeq::equalize(&AutoEqRequest::new(
        "Sennheiser HD 600",
        "oratory1990",
        "GRAS 45BC-10",
        "Harman over-ear 2018",
    ))?;
    println!(
        "AutoEQ HTTPS response: filters={}, preamp={}, fs={}",
        r.parametric_eq.filters.len(),
        r.parametric_eq.preamp,
        r.parametric_eq.fs
    );
    assert!(!r.to_preset(1).bands.is_empty());
    Ok(())
}
