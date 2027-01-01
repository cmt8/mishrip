//! D-1357. Shared names are checked at both ends of activation.
use card_model::{Supertype, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Trail Artist";
const ARTIST: &str = "Name:Test Trail Artist\nManaCost:1\nTypes:Creature Scout\nPT:1/2\n\
A:AB$ CopyPermanent | Cost$ T | Defined$ Targeted | RememberTokens$ True | NonLegendary$ True | ValidTgts$ Enchantment.YouCtrl+doesNotShareNameWith OtherYourBattlefield | SorcerySpeed$ True | SubAbility$ Wake | SpellDescription$ Text.\n\
SVar:Wake:DB$ Untap | Defined$ Self | ConditionDefined$ Remembered | ConditionPresent$ Card.Aura | SubAbility$ Read\n\
SVar:Read:DB$ Scry | ScryNum$ 1 | ConditionDefined$ Remembered | ConditionPresent$ Card.Aura | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Copy target enchantment you control with a unique name. Activate only as a sorcery.";
const AURA: &str = "Name:Test Ember Aura\nManaCost:1\nTypes:Legendary Enchantment Aura\nK:Enchant:Creature\nS:Mode$ Continuous | Affected$ Creature.EnchantedBy | AddPower$ 1\nOracle:Enchant creature";
const LAMP: &str = "Name:Test Mirror Lamp\nManaCost:1\nTypes:Enchantment\nOracle:";
const DOUBLE: &str = "Name:Test Twin Emblems\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Twice | Description$ Text.\nSVar:Twice:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
const COPY: &str = "Name:Test Ember Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Ember Wind\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";

fn scene() -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[ARTIST, AURA, LAMP, DOUBLE, COPY, KILL], &[]),
        1357,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    let source = sc.card(A, Battlefield, NAME);
    (sc, source)
}

fn copies(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.st.object(id).is_token)
        .collect()
}

#[test]
fn only_your_own_duplicate_names_prevent_activation_and_non_auras_skip_both_instructions() {
    let (mut sc, source) = scene();
    let lamp = sc.card(A, Battlefield, "Test Mirror Lamp");
    sc.card(B, Battlefield, "Test Mirror Lamp");
    sc.cards(A, Battlefield, &["Test Twin Emblems"; 2]);
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(source)).join(" ");
    for phrase in [
        "same name as another permanent you control",
        "if the token is an Aura",
        ", then scry 1",
        "sorcery",
    ] {
        assert!(
            text.to_lowercase().contains(&phrase.to_lowercase()),
            "{text}"
        );
    }
    s.activate(NAME);
    assert_eq!(
        s.options(),
        &[OptionDesc::Target {
            target: Target::Object(lamp)
        }]
    );
    s.target_object(lamp).pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
    s.respond(Response::Pick(vec![0]));
    assert_eq!(copies(&s).len(), 4);
    assert!(s.st.object(source).tapped);
    assert_eq!(s.kind(), ChoiceKind::Priority);
}

#[test]
fn an_intervening_copy_invalidates_the_target() {
    let (mut sc, source) = scene();
    let lamp = sc.card(A, Battlefield, "Test Mirror Lamp");
    sc.card(A, Hand, "Test Ember Echo");
    let mut s = Script::new(sc.build());
    s.activate(NAME).target_object(lamp);
    s.cast("Test Ember Echo")
        .target_object(lamp)
        .pass_all()
        .pass_all();
    assert!(s.st.object(source).tapped);
    assert_eq!(copies(&s).len(), 1);
}

#[test]
fn doubled_copies_each_attach_without_legendary_then_scry_once_even_after_removal() {
    for remove in [false, true] {
        let (mut sc, source) = scene();
        sc.card(A, Battlefield, "Test Twin Emblems");
        let host = sc.card(B, Battlefield, NAME);
        let aura = sc.card(A, Battlefield, "Test Ember Aura");
        sc.attach(aura, host);
        sc.card(A, Hand, "Test Ember Wind");
        let mut s = Script::new(sc.build());
        s.activate(NAME).target_object(aura);
        if remove {
            s.cast("Test Ember Wind").target_object(source).pass_all();
        }
        s.pass_all();
        // After removal only one host remains, so no choice.
        if !remove {
            for _ in 0..2 {
                assert_eq!(s.kind(), ChoiceKind::AuraHost);
                s.pick("attach", |_, o| *o == OptionDesc::Card { card: host });
            }
        }
        assert_eq!(copies(&s).len(), 2);
        for id in copies(&s) {
            let c = chars(&s.st, id);
            assert_eq!(c.attached_to, Some(host));
            assert!(!c.supertypes.contains(&Supertype::Legendary));
        }
        if !remove {
            assert!(!s.st.object(source).tapped);
        }
        assert_eq!((s.who(), s.kind()), (A, ChoiceKind::ScryBottom));
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for game in [&mut s, &mut saved] {
            game.respond(Response::Pick(vec![]));
            assert_eq!(game.kind(), ChoiceKind::Priority);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}

#[test]
fn unknown_conditions_or_extra_actions_stay_blocked() {
    for bad in [
        ARTIST.replacen("Card.Aura", "Card.Saga", 1),
        ARTIST.replacen("Remembered", "Targeted", 1),
        ARTIST.replace("ScryNum$ 1", "ScryNum$ 1 | Defined$ Opponent"),
        ARTIST.replace("OtherYourBattlefield", "OtherBattlefield"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
