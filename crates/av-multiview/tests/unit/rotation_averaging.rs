use super::*;

fn ring(count: u32) -> BTreeMap<IndexT, Matrix3<f64>> {
    (0..count)
        .map(|k| {
            let t = f64::from(k);
            let turn = Vector3::new(
                0.3 * t.sin(),
                std::f64::consts::TAU / f64::from(count) * t,
                0.1 * t,
            );
            (10 * k, rotation_exp(&turn))
        })
        .collect()
}

fn between(
    rotations: &BTreeMap<IndexT, Matrix3<f64>>,
    first: IndexT,
    second: IndexT,
    weight: f64,
) -> Relation {
    Relation {
        first,
        second,
        second_from_first: rotations[&second] * rotations[&first].transpose(),
        weight,
    }
}

/// The largest angle between the relative rotations found and those meant.
fn error(found: &BTreeMap<IndexT, Matrix3<f64>>, meant: &BTreeMap<IndexT, Matrix3<f64>>) -> f64 {
    let (first, start) = found.first_key_value().unwrap();
    let shift = start.transpose() * meant[first];
    found
        .iter()
        .map(|(id, r)| rotation_vector(&(r * shift * meant[id].transpose())).norm())
        .fold(0.0, f64::max)
}

#[test]
fn exact_relations_give_the_rotations() {
    let meant = ring(9);
    let ids: Vec<IndexT> = meant.keys().copied().collect();
    let mut relations = Vec::new();
    for k in 0..9 {
        for step in [1, 2] {
            let weight = (20 * k + 5 * step) as f64;
            relations.push(between(&meant, ids[k], ids[(k + step) % 9], weight));
        }
    }
    // Two alone, which nothing connects to the others.
    relations.push(Relation {
        first: 1000,
        second: 1001,
        ..relations[0]
    });
    for method in [Method::L1, Method::L2] {
        let found = average(&relations, method).unwrap();
        assert_eq!(found.len(), 9);
        assert!(error(&found, &meant) < 1e-7, "{method:?}");
    }
    // A single pair, where nothing is left to correct.
    for method in [Method::L1, Method::L2] {
        assert!(error(&average(&relations[..1], method).unwrap(), &meant) < 1e-7);
    }
    assert!(average(&[], Method::L2).is_none());
}

#[test]
fn wrong_relations_do_not_pull_the_rotations() {
    let meant = ring(8);
    let ids: Vec<IndexT> = meant.keys().copied().collect();
    for (weight, wrong_weight) in [(1.0, 0.5), (300.0, 40.0)] {
        let mut relations = Vec::new();
        for k in 0..8 {
            for step in [1, 2, 3] {
                relations.push(between(&meant, ids[k], ids[(k + step) % 8], weight));
            }
        }
        for wrong in [0, 9] {
            relations[wrong].second_from_first = rotation_exp(&Vector3::new(0.6, 0.1, 0.0));
            relations[wrong].weight = wrong_weight;
        }
        let l1 = error(&average(&relations, Method::L1).unwrap(), &meant);
        assert!(l1 < 1e-2, "{l1} with weights of {weight}");
        let l2 = error(&average(&relations, Method::L2).unwrap(), &meant);
        assert!(l2 < 2e-2, "{l2} with weights of {weight}");
    }
}
