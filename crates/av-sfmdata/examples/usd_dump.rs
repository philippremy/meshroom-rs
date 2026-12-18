//! Prints everything in a composed USD stage, one line for each prim and property, so that
//! `baseline/compare_convert.py` can compare what upstream and the port write.
//!
//! Usage: `usd_dump <file.usd[a|c]>`

use openusd::usd::{Prim, Stage};
use openusd::vt::Value;

fn dump(prim: &Prim) -> Result<(), Box<dyn std::error::Error>> {
    let path = prim.path();
    let type_name = prim.type_name()?;
    println!("{path} prim {:?}", type_name.as_deref().unwrap_or(""));
    for key in ["specifier", "kind", "apiSchemas"] {
        if let Some(value) = prim.metadata::<Value>(key)? {
            println!("{path}:{key} = {value:?}");
        }
    }

    let mut names: Vec<String> = prim
        .property_names()?
        .iter()
        .map(ToString::to_string)
        .collect();
    names.sort();
    for name in names {
        let attribute = prim.attribute(&name);
        match attribute.type_name()? {
            Some(type_name) => {
                let value = attribute.get::<Value>()?;
                let interpolation = attribute.metadata::<Value>("interpolation")?;
                println!(
                    "{path}.{name} {type_name:?} custom={} {:?} {interpolation:?} = {value:?}",
                    attribute.is_custom()?,
                    attribute.variability()?.unwrap_or_default(),
                );
            }
            None => {
                let relationship = prim.relationship(&name);
                println!(
                    "{path}.{name} custom={} {:?} -> {:?}",
                    relationship.is_custom()?,
                    relationship.metadata::<Value>("variability")?,
                    relationship.targets()?,
                );
            }
        }
    }
    for child in prim.children()? {
        dump(&child)?;
    }
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = std::env::args().nth(1).ok_or("usage: usd_dump <file>")?;
    let stage = Stage::open(file.as_str())?;
    println!("default prim {:?}", stage.default_prim());
    let top = stage.prim("/")?;
    for key in [
        "upAxis",
        "metersPerUnit",
        "documentation",
        "customLayerData",
    ] {
        println!("layer:{key} = {:?}", top.metadata::<Value>(key)?);
    }
    for prim in top.children()? {
        dump(&prim)?;
    }
    if let Some(error) = stage.composition_errors().first() {
        return Err(error.to_string().into());
    }
    Ok(())
}
