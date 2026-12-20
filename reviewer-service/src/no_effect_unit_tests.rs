//! Pure tests of the "no effect" module's query spelling and gain check (issue 321). The
//! older pure and live tests are in `no_effect_tests.rs`, which is at the size cap.

use reviewer_domain::{LabEffectRole, RoleRuledOut, RoleSource};
use uuid::Uuid;

use super::{drug_predicate, has_all_four_roles};

#[test]
fn one_drug_is_compared_with_equals_and_any_other_number_with_any() {
    // `=` lets the planner push the one drug into lab_effect_coverage's aggregate; with
    // `= ANY` it builds the coverage of the whole registry first (final review, issue 321).
    let one = [Uuid::nil()];
    assert_eq!(drug_predicate("c.moiety_uuid", &one), "c.moiety_uuid = $1");
    let two = [Uuid::nil(), Uuid::max()];
    assert_eq!(
        drug_predicate("c.moiety_uuid", &two),
        "c.moiety_uuid = ANY($1)"
    );
    assert_eq!(drug_predicate("moiety_uuid", &[]), "moiety_uuid = ANY($1)");
}

/// A role row from this ruling.
fn row(role: LabEffectRole) -> RoleRuledOut {
    RoleRuledOut {
        role,
        source: RoleSource::ThisRuling,
    }
}

#[test]
fn a_gain_needs_all_four_distinct_roles() {
    use LabEffectRole::{Causes, Interferes, Monitoring, MoreDangerous};
    assert!(has_all_four_roles(&[
        row(Causes),
        row(MoreDangerous),
        row(Monitoring),
        row(Interferes),
    ]));
    // Two rulings on one role still make one role: five rows, four roles.
    assert!(has_all_four_roles(&[
        row(Causes),
        row(Causes),
        row(MoreDangerous),
        row(Monitoring),
        row(Interferes),
    ]));
    // A rival commit between the coverage read and the role read can leave one to three.
    assert!(!has_all_four_roles(&[]));
    assert!(!has_all_four_roles(&[row(Causes)]));
    assert!(!has_all_four_roles(&[
        row(Causes),
        row(Causes),
        row(MoreDangerous),
        row(Monitoring),
    ]));
}
