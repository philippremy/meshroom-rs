use super::*;

#[test]
fn metadata_round_trips_and_sorts() {
    let md = MetaData::new()
        .with("schema", "AbcGeom_Xform_v3")
        .with("a", "b")
        .with("empty", "");
    assert_eq!(md.serialize(), "a=b;schema=AbcGeom_Xform_v3");
    assert_eq!(MetaData::deserialize(&md.serialize()), md);
}
