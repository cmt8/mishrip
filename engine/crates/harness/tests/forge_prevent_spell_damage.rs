//! D-2461. CR 608.2b,c, 615, 700.2, 701.14, 707.10. Invented inputs.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const PACT: &str = "Name:Test River Pact\nManaCost:0\nTypes:Instant\n\
A:SP$ Charm | Choices$ Shield,Tax,Mark,Contest | CharmNum$ 2\n\
SVar:Shield:DB$ Effect | TgtZone$ Stack | ValidTgts$ Instant,Sorcery | ExileOnMoved$ Stack | RememberObjects$ TargetedSource | StaticAbilities$ Hush\n\
SVar:Hush:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Stack | AddKeyword$ Prevent all damage that would be dealt by CARDNAME.\n\
SVar:Tax:DB$ Sacrifice | SacValid$ Enchantment | ValidTgts$ Player\n\
SVar:Mark:DB$ PutCounter | CounterNum$ 1 | CounterType$ P1P1 | ValidTgts$ Creature\n\
SVar:Contest:DB$ Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Other\n\
SVar:Other:DB$ Fight | ValidTgts$ Creature.YouDontCtrl | Defined$ ParentTarget\n\
Oracle:Choose two. Prevent damage the targeted instant or sorcery spell would deal this turn. Target creature you control fights target creature you don't control.";
const BLAST: &str = "Name:Test River Shock\nManaCost:0\nTypes:Sorcery\n\
A:SP$ DealDamage | Defined$ You | NumDmg$ 2 | SubAbility$ Echo\n\
SVar:Echo:DB$ DealDamage | Defined$ You | NumDmg$ 3\nOracle:Text.";
const COPY: &str = "Name:Test River Echo\nManaCost:0\nTypes:Instant\n\
A:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell\nOracle:Copy target instant or sorcery spell.";
const STOP: &str = "Name:Test River Stop\nManaCost:0\nTypes:Instant\n\
A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card\nOracle:Counter target spell.";
const DUEL: &str = "Name:Test River Duel\nManaCost:0\nTypes:Instant\n\
A:SP$ Pump | ValidTgts$ Creature.YouCtrl | SubAbility$ Other\n\
SVar:Other:DB$ Fight | Defined$ ParentTarget | ValidTgts$ Creature.YouDontCtrl\n\
Oracle:Target creature you control fights target creature you don't control.";
const LAW: &str = "Name:Test Open River\nManaCost:0\nTypes:Enchantment\n\
S:Mode$ CantPreventDamage | Description$ Text.\nOracle:Text.";
const CUB: &str = "Name:Test River Cub\nManaCost:0\nTypes:Creature Bear\nPT:2/2\nOracle:Text.";
const COIN: &str = "Name:Test River Coin\nManaCost:0\nTypes:Artifact\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[PACT, BLAST, COPY, STOP, DUEL, LAW, CUB, COIN], &[]),
        2461,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
        sc.card(p, Battlefield, "Test River Cub");
    }
    sc.cards(
        A,
        Hand,
        &[
            "Test River Pact",
            "Test River Shock",
            "Test River Echo",
            "Test River Duel",
            "Test River Stop",
            "Test River Coin",
        ],
    );
    sc
}

fn choose(s: &mut Script, modes: [u8; 2]) -> &mut Script {
    s.cast("Test River Pact");
    let positions = modes
        .into_iter()
        .map(|i| {
            s.options()
                .iter()
                .position(|o| matches!(o,OptionDesc::Mode{index} if *index==i))
                .unwrap()
        })
        .collect();
    s.respond(Response::Pick(positions))
}

#[test]
fn spell_identity_survives_save_but_does_not_cover_a_copy() {
    let mut s = Script::new(scene().build());
    let pact = s.find(A, Hand, "Test River Pact").unwrap();
    let text = rules_text(s.st.card_def(pact)).join(" ").to_lowercase();
    assert!(
        text.contains("target instant or sorcery spell") && text.contains("prevent all damage"),
        "{text}"
    );
    s.cast("Test River Shock");
    let spell = s.st.stack[0].id;
    choose(&mut s, [0, 1])
        .target_object(spell)
        .target_player(B)
        .pass_all();
    s.st = load_json(&save_json(&s.st)).unwrap();
    s.cast("Test River Echo")
        .target_object(spell)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 15);
    s.pass_all();
    assert_eq!(s.st.player(A).life, 15);
}

#[test]
fn creatures_instructed_to_fight_are_the_damage_sources() {
    let mut s = Script::new(scene().build());
    let a = s.find(A, Battlefield, "Test River Cub").unwrap();
    let b = s.find(B, Battlefield, "Test River Cub").unwrap();
    s.cast("Test River Coin")
        .cast("Test River Duel")
        .target_object(a)
        .target_object(b);
    let spell = s.st.stack[1].id;
    choose(&mut s, [0, 1]);
    assert_eq!(s.options().len(), 1, "the artifact spell isn't eligible");
    s.target_object(spell)
        .target_player(A)
        .pass_all()
        .pass_all();
    for p in [A, B] {
        assert!(s.find(p, Graveyard, "Test River Cub").is_some());
    }
}

#[test]
fn the_same_creature_can_be_marked_before_fighting() {
    let mut s = Script::new(scene().build());
    let a = s.find(A, Battlefield, "Test River Cub").unwrap();
    let b = s.find(B, Battlefield, "Test River Cub").unwrap();
    choose(&mut s, [2, 3])
        .target_object(a)
        .target_object(a)
        .target_object(b)
        .pass_all();
    assert_eq!(s.find(A, Battlefield, "Test River Cub"), Some(a));
    assert!(s.find(B, Graveyard, "Test River Cub").is_some());
}

#[test]
fn an_illegal_spell_target_does_not_stop_the_other_chosen_mode() {
    let mut s = Script::new(scene().build());
    let a = s.find(A, Battlefield, "Test River Cub").unwrap();
    s.cast("Test River Shock");
    let spell = s.st.stack[0].id;
    choose(&mut s, [0, 2]).target_object(spell).target_object(a);
    s.cast("Test River Stop")
        .target_object(spell)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert!(s.st.lasting.is_empty());
    assert_eq!(engine_core::layers::chars(&s.st, a).power, Some(3));
}

#[test]
fn prevention_restrictions_still_apply() {
    let mut sc = scene();
    sc.card(A, Battlefield, "Test Open River");
    let mut s = Script::new(sc.build());
    s.cast("Test River Shock");
    let spell = s.st.stack[0].id;
    choose(&mut s, [0, 1])
        .target_object(spell)
        .target_player(B)
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, 15);
}

#[test]
fn only_the_exact_source_scope_duration_and_prevention_compile() {
    assert!(forge_test_blockers(PACT).is_empty());
    for bad in [
        PACT.replace("Instant,Sorcery", "Card"),
        PACT.replace("Card.IsRemembered", "Card"),
        PACT.replace("ExileOnMoved$ Stack", "Duration$ Permanent"),
        PACT.replace("AffectedZone$ Stack", "AffectedZone$ Battlefield"),
        PACT.replace("Prevent all damage", "Prevent all combat damage"),
        PACT.replace("this turn", "next turn"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn the_stack_reference_cannot_grant_an_unrelated_replacement() {
    use card_model::{AbilityDef, CardScript, Replaces};
    let catalog = forge_test_catalog(&[PACT], &[]);
    let mut script = CardScript {
        verified: true,
        tests: vec!["pact".into()],
        card: catalog
            .get(catalog.find("Test River Pact").unwrap())
            .clone(),
    };
    assert!(card_db::validate(&script, card_db::Strictness::Strict).is_empty());
    let AbilityDef::Replacement {
        replaces: Replaces::Damage { by, .. },
        ..
    } = &mut script.card.granted[0]
    else {
        unreachable!()
    };
    *by = None;
    assert!(
        card_db::validate(&script, card_db::Strictness::Strict)
            .iter()
            .any(|s| s.contains("targeted spell needs its own damage prevention"))
    );
}
