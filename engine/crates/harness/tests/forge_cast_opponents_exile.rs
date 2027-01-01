//! D-2360. CR 111.8, 406.3, 608.2g–h. Invented cards.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Midnight Walker";
const WALKER:&str="Name:Test Midnight Walker
ManaCost:0
Types:Legendary Planeswalker Ashiok
Loyalty:8
A:AB$ Token | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | TokenScript$ ub_2_3_test_dream | TokenOwner$ You | SpellDescription$ Text.
A:AB$ ChangeZone | Cost$ SubCounter<3/LOYALTY> | Planeswalker$ True | ValidTgts$ Permanent.nonLand | Origin$ Battlefield | Destination$ Hand | SubAbility$ Take | SpellDescription$ Text.
SVar:Take:DB$ ChangeZone | Origin$ Hand | Destination$ Exile | ChangeType$ Card | Mandatory$ True | DefinedPlayer$ TargetedOwner | Chooser$ TargetedOwner
A:AB$ Play | Cost$ SubCounter<7/LOYALTY> | Planeswalker$ True | Ultimate$ True | Valid$ Card.faceUp+OwnedBy Player.Opponent | ValidSA$ Spell | ValidZone$ Exile | WithoutManaCost$ True | Amount$ 3 | Optional$ True | SpellDescription$ Text.
Oracle:Text.";
const TOKEN: (&str, &str) = (
    "ub_2_3_test_dream",
    "Name:Test Midnight Dream
ManaCost:no cost
Colors:blue,black
Types:Creature Nightmare
PT:2/3
T:Mode$ Attacks | ValidCard$ Card.Self | Execute$ Fall | TriggerDescription$ Text.
T:Mode$ Blocks | ValidCard$ Card.Self | Execute$ Fall | Secondary$ True | TriggerDescription$ Text.
SVar:Fall:DB$ Dig | Defined$ Player.Opponent | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile
Oracle:Text.",
);
const FOX: &str = "Name:Test Midnight Fox\nManaCost:4\nTypes:Creature Fox\nPT:3/3\nOracle:";
const LOVE: &str = "Name:Test Midnight Sleep\nManaCost:4 W\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 3\nOracle:Text.";
const LIGHT: &str = "Name:Test Midnight Light\nManaCost:X G\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X\nSVar:X:Count$xPaid\nOracle:Text.";
const REMOVE: &str = "Name:Test Midnight Salt\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const SPEED: &str = "Name:Test Midnight Run\nManaCost:0\nTypes:Instant\nA:SP$ Pump | ValidTgts$ Creature | KW$ Haste | SpellDescription$ Text.\nOracle:Text.";
const PRICE: &str = "Name:Test Midnight Price\nManaCost:2 G\nTypes:Instant\nA:SP$ GainLife | Cost$ 2 G Discard<1/Card> | LifeAmount$ 7\nOracle:Text.";
const MODAL: &str = "Name:Test Midnight Gate\nManaCost:no cost\nTypes:Land\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Midnight Gift\nManaCost:4 R\nTypes:Sorcery\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[WALKER, FOX, LOVE, LIGHT, REMOVE, SPEED, PRICE, MODAL],
            &[TOKEN],
        ),
        2360,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 9);
    }
    sc.card(A, Hand, NAME);
    sc
}
fn ability(sc: Scenario, index: u16) -> Script {
    let mut s = Script::new(sc.build());
    s.cast(NAME).pass_all();
    let walker = s.find(A, Battlefield, NAME).unwrap();
    let text = rules_text(s.st.card_def(walker)).join(" ");
    assert!(text.contains("face-up cards your opponents own"), "{text}");
    s.pick("activate",|_,o|matches!(o,OptionDesc::ActivateAbility{source,ability} if *source==walker && ability.index==index));
    s
}

#[test]
fn a_created_attacker_exiles_two_from_each_opponent() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Midnight Run");
    let mut s = ability(sc, 1);
    s.pass_all();
    let attacker =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.st.object(id).is_token)
            .unwrap();
    s.cast("Test Midnight Run")
        .target_object(attacker)
        .pass_all();
    s.pass_all()
        .pass_all()
        .pick("attack", |_, o| {
            *o == OptionDesc::Attack {
                attacker,
                defender: B,
            }
        })
        .pass_all();
    for p in [B, C] {
        assert_eq!(
            s.st.zones
                .exile
                .iter()
                .filter(|&&id| s.st.object(id).owner == p)
                .count(),
            2
        );
    }
    assert_eq!(s.st.zones.exile.len(), 4);
}

#[test]
fn the_returned_card_is_eligible_for_its_owner_even_if_controlled_by_another_player() {
    for token in [false, true] {
        let mut sc = scene();
        let fox = sc.card(B, Battlefield, "Test Midnight Fox");
        let o = sc.st.objects.get_mut(&fox).unwrap();
        o.controller = C;
        o.is_token = token;
        let other = sc.card(B, Hand, "Test Midnight Sleep");
        sc.card(C, Hand, "Test Midnight Light");
        let mut s = ability(sc, 2);
        s.target_object(fox).pass_all();
        assert_eq!(s.who(), B);
        assert_eq!(s.options().len(), if token { 1 } else { 2 });
        let card = if token {
            other
        } else {
            s.find(B, Hand, "Test Midnight Fox").unwrap()
        };
        s.pick("exile", |_, o| *o == OptionDesc::Card { card });
        assert!(
            s.find(
                B,
                Exile,
                if token {
                    "Test Midnight Sleep"
                } else {
                    "Test Midnight Fox"
                }
            )
            .is_some()
        );
        assert!(s.find(C, Hand, "Test Midnight Light").is_some());
    }
}

#[test]
fn illegal_permanent_skips_the_exile() {
    let mut sc = scene();
    let fox = sc.card(B, Battlefield, "Test Midnight Fox");
    sc.card(B, Hand, "Test Midnight Sleep");
    sc.card(A, Hand, "Test Midnight Salt");
    let mut s = ability(sc, 2);
    s.target_object(fox)
        .cast("Test Midnight Salt")
        .target_object(fox)
        .pass_all()
        .pass_all();
    assert!(s.st.stack.is_empty() && s.st.zones.exile.is_empty());
    assert!(s.find(B, Hand, "Test Midnight Sleep").is_some());
}
fn cast(s: &mut Script, id: ObjectId) {
    s.pick("cast", |_, o| *o == OptionDesc::Card { card: id })
        .pay();
}
#[test]
fn cast_only_eligible_faces_stop_early_or_resolve_three_casts_in_reverse_order() {
    let mut sc = scene();
    let spell = sc.card(B, Exile, "Test Midnight Sleep");
    let modal = sc.card(C, Exile, "Test Midnight Gate");
    let x = sc.card(B, Exile, "Test Midnight Light");
    let last = sc.card(C, Exile, "Test Midnight Fox");
    let hidden = sc.card(B, Exile, "Test Midnight Sleep");
    sc.st.objects.get_mut(&hidden).unwrap().face_down = Some(card_model::FaceDown::Exiled);
    let own = sc.card(A, Exile, "Test Midnight Sleep");
    let extra = sc.card(B, Exile, "Test Midnight Price");
    sc.card(C, Exile, "Forest");
    let mut s = ability(sc, 3);
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }));
    assert_eq!(s.options().len(), 4, "{:?}", s.options());
    for id in [hidden, own, extra, modal] {
        assert!(!s.options().contains(&OptionDesc::Card { card: id }));
    }
    cast(&mut s, spell);
    let mut stopped = Script::new(load_json(&save_json(&s.st)).unwrap());
    stopped.respond(Response::Pick(Vec::new()));
    assert_eq!(stopped.st.stack.len(), 1);
    stopped.pass_all();
    assert_eq!(stopped.st.player(A).life, 43);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.pick("back", |_, o| {
            *o == OptionDesc::CastFace {
                card: modal,
                face: 1,
            }
        })
        .pay();
        cast(g, x);
        assert_eq!(g.st.stack.len(), 3);
        assert_eq!(g.kind(), ChoiceKind::Priority);
        assert!(g.st.zones.exile.contains(&last));
        g.pass_all();
        assert_eq!(g.st.player(A).life, 40);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 44);
        g.pass_all();
        assert_eq!(g.st.player(A).life, 47);
        assert!(g.find(C, Graveyard, "Test Midnight Gate").is_some());
    }
    assert_eq!(copy.st.state_hash(), s.st.state_hash());
}

#[test]
fn unmatched_owners_zones_and_optional_parameters_stay_blocked() {
    let text = WALKER
        .lines()
        .filter(|line| !line.contains("TokenScript"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(forge_test_blockers(&text).is_empty());
    for bad in [
        text.replace("Chooser$ TargetedOwner", "Chooser$ You"),
        text.replace("faceUp+", ""),
        text.replace("Optional$ True", "Optional$ False"),
        text.replace("Amount$ 3", "Amount$ All"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
