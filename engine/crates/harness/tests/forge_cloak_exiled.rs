//! D-2248. See docs/rules-notes/d2248-cloak-exiled.md.
use card_model::{CardDefId, FaceDown, describe::rules_text};
use engine_core::{
    GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, layers::chars,
    objects::MergedPart, player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Veiled Passage";
const SPELL: &str = "Name:Test Veiled Passage\nManaCost:0\nTypes:Instant\n\
A:SP$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Permanent.nonLand | TargetMin$ 0 | TargetMax$ Seats | TargetsForEachPlayer$ True | RememberLKI$ True | SubAbility$ Hide | SpellDescription$ Text.\n\
SVar:Seats:PlayerCountPlayers$Amount\n\
SVar:Hide:DB$ Cloak | Amount$ 1 | Defined$ TopOfLibrary | DefinedPlayer$ RememberedController | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const CUP: &str = "Name:Test Veiled Cup\nManaCost:1\nTypes:Artifact\nOracle:";
const CAT: &str = "Name:Test Veiled Cat\nManaCost:0\nTypes:Creature Cat\nPT:1/3\nOracle:";
const MINT: &str = "Name:Test Veiled Islander\nManaCost:0\nTypes:Sorcery\nA:SP$ Token | TokenScript$ test_veiled_seal | SpellDescription$ Text.\nOracle:Text.";
const TOKEN: (&str, &str) = (
    "test_veiled_seal",
    "Name:Test Veiled Seal\nManaCost:no cost\nTypes:Creature Seal\nColors:blue\nPT:1/1\nOracle:",
);
const STEAL: &str = "Name:Test Veiled Loan\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SPELL, CUP, CAT, STEAL, MINT], &[TOKEN]),
        2248,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.card(p, Battlefield, "Forest");
    }
    sc.cards(A, Hand, &[NAME, "Test Veiled Loan"]);
    sc
}

fn cloaked(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).face_down == Some(FaceDown::Cloak))
        .collect()
}

#[test]
fn each_optional_slot_rechecks_control_and_a_token_counts_before_it_ceases_to_exist() {
    let mut sc = scene();
    let own = sc.card(A, Battlefield, "Test Veiled Cup");
    let theirs = sc.card(B, Battlefield, "Test Veiled Cat");
    let token = sc.card(C, Battlefield, TOKEN.0);
    for p in [A, B, C] {
        sc.card(p, Library, "Test Veiled Cat");
    }
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Hand, NAME).unwrap()))
        .join(" ")
        .to_lowercase();
    assert!(
        text.contains("for each player, exile up to one target nonland permanent")
            && text.contains("cloaks"),
        "{text}"
    );
    s.cast(NAME);
    for target in [own, theirs, token] {
        assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert_eq!(s.options().len(), 1);
        s.target_object(target);
    }
    s.cast("Test Veiled Loan").target_object(theirs).pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(chars(&g.st, theirs).controller, A);
        assert!(g.find(A, Exile, "Test Veiled Cup").is_some());
        assert!(!g.st.objects.contains_key(&token));
        assert_eq!(g.st.zones.list(Library, B).len(), 1);
        assert_eq!(cloaked(g).len(), 2);
        for id in cloaked(g) {
            let pane = chars(&g.st, id);
            assert!(matches!(pane.controller, A | C));
            assert_eq!((pane.power, pane.toughness), (Some(2), Some(2)));
            assert_eq!(pane.abilities[0].card, CardDefId::DISGUISED);
            for p in [A, B, C] {
                let view = player_view(&g.st, p);
                let card = view.battlefield.iter().find(|o| o.id == id).unwrap();
                assert_eq!(card.underneath.is_some(), p == pane.controller);
            }
        }
        g.pick("turn up", |_, o| matches!(o, OptionDesc::TurnFaceUp { .. }));
        assert_eq!(cloaked(g).len(), 1);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_borrowed_permanent_cloaks_for_its_controller_and_an_empty_library_stays_empty() {
    let mut sc = scene();
    let borrowed = sc.card(B, Battlefield, "Test Veiled Cup");
    let other = sc.card(C, Battlefield, "Test Veiled Cat");
    sc.card(A, Library, "Test Veiled Cup");
    sc.card(B, Library, "Test Veiled Cat");
    let mut s = Script::new(sc.build());
    s.cast("Test Veiled Loan")
        .target_object(borrowed)
        .pass_all();
    s.cast(NAME)
        .target_object(borrowed)
        .target_object(other)
        .pass_all();
    assert!(s.find(B, Exile, "Test Veiled Cup").is_some());
    assert!(s.find(C, Exile, "Test Veiled Cat").is_some());
    assert_eq!(cloaked(&s).len(), 1);
    assert_eq!(s.st.object(cloaked(&s)[0]).owner, A);
    assert_eq!(s.st.zones.list(Library, B).len(), 1);
}

#[test]
fn a_merged_permanent_gives_exactly_one_cloak_and_passing_every_slot_gives_none() {
    for skip in [false, true] {
        let mut sc = scene();
        let top = sc.card(B, Battlefield, "Test Veiled Cat");
        let under = sc.card(B, Battlefield, "Test Veiled Cat");
        let part = MergedPart::of(sc.st.object(under));
        sc.st.zones.battlefield.retain(|&id| id != under);
        sc.st.objects.remove(&under);
        sc.st.objects.get_mut(&top).unwrap().merged.push(part);
        sc.library(B, "Mountain", 3);
        let mut s = Script::new(sc.build());
        s.cast(NAME);
        if skip {
            s.respond(Response::Pick(vec![]));
        } else {
            s.target_object(top);
        }
        s.pass_all();
        if !skip && s.decision().prim == Primitive::Order {
            s.respond(Response::Order(vec![0, 1]));
        }
        assert_eq!(s.st.zones.exile.len(), if skip { 0 } else { 2 });
        assert_eq!(cloaked(&s).len(), usize::from(!skip));
    }
}

#[test]
fn malformed_target_scope_and_cloak_recipient_stay_blocked() {
    for bad in [
        SPELL.replace("TargetMin$ 0", "TargetMin$ 1"),
        SPELL.replace("TargetsForEachPlayer$ True", "TargetsForEachPlayer$ False"),
        SPELL.replace("PlayerCountPlayers", "PlayerCountOpponents"),
        SPELL.replace("RememberLKI", "RememberChanged"),
        SPELL.replace("RememberedController", "RememberedOwner"),
        SPELL.replace("Amount$ 1", "Amount$ 2"),
        SPELL.replace("TopOfLibrary", "Self"),
        SPELL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
