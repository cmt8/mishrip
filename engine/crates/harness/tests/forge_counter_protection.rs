//! D-1577. See docs/rules-notes/d1577-counter-protection.md.
use card_model::{CounterKind, PlayerRule, Quality, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, player_view,
    players::protections, stack::Target, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const OFFER: &str = "Name:Test River Bargain\nManaCost:W\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Creature.IsCommander+YouOwn | AddTrigger$ Arrive & Morning | Description$ Text.\n\
SVar:Arrive:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Offer | TriggerDescription$ Text.\n\
SVar:Morning:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Offer | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Offer:DB$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Accept | SubAbility$ Grow\n\
SVar:Accept:DB$ ChooseCard | Defined$ RememberedPlayer | Amount$ 1 | MinAmount$ 0 | Choices$ Creature.RememberedPlayerCtrl | RememberChosen$ True\n\
SVar:Grow:DB$ PutCounterAll | Placer$ Controller | ValidCards$ Creature.IsRemembered | CounterType$ P1P1 | CounterNum$ 3 | SubAbility$ Guard\n\
SVar:Guard:DB$ Pump | Defined$ You | KW$ Protection:Player.PlayerUID_ChosenPlayerUID:ChosenPlayerName | DefinedKW$ RememberedController.Opponent | Duration$ UntilYourNextTurn | SubAbility$ Clear\n\
SVar:Clear:DB$ Cleanup | ClearChosenCard$ True | ClearRemembered$ True\nOracle:Text.";
const COMMANDER: &str = "Name:Test River Chief\nManaCost:0\nTypes:Legendary Creature Merfolk\nPT:2/2\nK:Flash\nOracle:Flash";
const FISH: &str =
    "Name:Test River Fish\nManaCost:1\nTypes:Creature Fish\nPT:1/1\nK:Shroud\nOracle:Shroud";
const BARRED: &str = "Name:Test Icy Fish\nManaCost:1\nTypes:Creature Fish\nPT:1/1\nS:Mode$ CantPutCounter | ValidCard$ Card.Self+inZoneBattlefield | Description$ Text.\nOracle:Text.";
const AURA: &str =
    "Name:Test River Mark\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Player\nOracle:Text.";
const BOLT: &str = "Name:Test River Spark\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | ValidTgts$ Any | NumDmg$ 2 | SpellDescription$ Text.\nOracle:Text.";
const WAVE: &str = "Name:Test River Wave\nManaCost:0\nTypes:Instant\nA:SP$ DamageAll | ValidPlayers$ Player.Opponent | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const END: &str = "Name:Test River Calm\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
fn scene(active: PlayerId) -> (Scenario, ObjectId, ObjectId, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[OFFER, COMMANDER, FISH, BARRED, AURA, BOLT, WAVE, END],
            &[],
        ),
        1577,
    );
    sc.turn(active, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    let grant = sc.card(A, Battlefield, "Test River Bargain");
    let b = sc.card(B, Battlefield, "Test River Fish");
    let c = sc.card(C, Battlefield, "Test River Fish");
    sc.card(B, Battlefield, "Test Icy Fish");
    (sc, grant, b, c)
}
fn choose(s: &mut Script, p: PlayerId, card: Option<ObjectId>) {
    assert_eq!(s.who(), p);
    assert_eq!(
        s.kind(),
        ChoiceKind::ChooseForCounters {
            kind: CounterKind::PlusOne,
            count: 3
        }
    );
    if let Some(id) = card {
        s.pick("pay", |_, o| *o == OptionDesc::Card { card: id });
    } else {
        s.respond(Response::Pick(Vec::new()));
    }
}
fn advance(s: &mut Script, p: PlayerId, step: Step) {
    for _ in 0..90 {
        if s.st.turn.active == p && s.st.turn.step == step && s.kind() == ChoiceKind::Priority {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers => s.respond(Response::Pick(Vec::new())),
            k => panic!("{k:?}"),
        };
    }
    panic!("missed {p:?} {step:?}");
}
#[test]
fn accepting_protects_the_controller_from_only_the_opponent_who_paid() {
    let (mut sc, grant, b, _) = scene(B);
    sc.commander(A, Hand, "Test River Chief");
    let curse = sc.card(B, Battlefield, "Test River Mark");
    let keep = sc.card(C, Battlefield, "Test River Mark");
    sc.attach_to_player(curse, A);
    sc.attach_to_player(keep, A);
    for p in [B, C] {
        sc.card(p, Hand, "Test River Spark");
    }
    sc.card(B, Hand, "Test River Wave");
    sc.card(B, Hand, "Test River Calm");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(grant)).join(" ");
    assert!(
        text.contains("protection from that player until your next turn"),
        "{text}"
    );
    s.pass().pass().cast("Test River Chief").pass_all();
    let chief = *s.st.zones.battlefield.last().unwrap();
    s.cast("Test River Calm")
        .target_object(grant)
        .pass_all()
        .pass_all();
    assert_eq!(s.options(), [OptionDesc::Card { card: b }]);
    choose(&mut s, B, Some(b));
    assert_eq!(s.st.object(b).counters_of(CounterKind::PlusOne), 0);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        choose(g, C, None);
        choose(g, A, Some(chief));
        assert_eq!(g.st.object(b).counters_of(CounterKind::PlusOne), 3);
        assert_eq!(g.st.object(chief).counters_of(CounterKind::PlusOne), 3);
        assert_eq!(protections(&g.st, A), [Quality::Player(Some(B.0))]);
        assert!(protections(&g.st, B).is_empty());
        assert!(
            player_view(&g.st, C).players[A.index()]
                .rules
                .contains(&PlayerRule::Protection(Quality::Player(Some(B.0))))
        );
        assert!(!g.st.zones.battlefield.contains(&curse));
        assert!(g.st.zones.battlefield.contains(&keep));
        g.cast("Test River Wave").pass_all();
        assert_eq!((g.st.player(A).life, g.st.player(C).life), (40, 37));
        g.cast("Test River Spark");
        assert!(!g.has(|_, o| *o
            == OptionDesc::Target {
                target: Target::Player(A)
            }));
        g.target_object(chief)
            .pass_all()
            .pass()
            .cast("Test River Spark")
            .target_player(A)
            .pass_all();
        assert_eq!(g.st.player(A).life, 38);
        advance(g, C, Step::End);
        assert!(!protections(&g.st, A).is_empty());
        advance(g, A, Step::Upkeep);
        assert!(protections(&g.st, A).is_empty());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn an_upkeep_trigger_can_protect_from_multiple_opponents() {
    let (mut sc, _, b, c) = scene(C);
    sc.commander(A, Battlefield, "Test River Chief");
    let mut s = Script::new(sc.build());
    advance(&mut s, A, Step::Upkeep);
    s.pass_all();
    choose(&mut s, A, None);
    choose(&mut s, B, Some(b));
    choose(&mut s, C, Some(c));
    s.st = load_json(&save_json(&s.st)).unwrap();
    assert_eq!(
        protections(&s.st, A),
        [Quality::Player(Some(B.0)), Quality::Player(Some(C.0))]
    );
}
#[test]
fn a_granted_ability_can_pair_entering_and_leaving() {
    let grant = "Name:Test River Guide\nManaCost:1\nTypes:Enchantment\n\
S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddTrigger$ Arrive & Leave | Description$ Text.\n\
SVar:Arrive:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Learn | TriggerDescription$ Text.\n\
SVar:Leave:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Any | ValidCard$ Card.Self | Execute$ Learn | Secondary$ True | TriggerDescription$ Text.\n\
SVar:Learn:DB$ Draw\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(&[grant, COMMANDER, BOLT], &[]),
        1577,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 8);
    }
    sc.card(A, Battlefield, "Test River Guide");
    sc.card(A, Hand, "Test River Chief");
    sc.card(B, Hand, "Test River Spark");
    let mut s = Script::new(sc.build());
    s.cast("Test River Chief").pass_all().pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 1);
    s.pass()
        .cast("Test River Spark")
        .target("Test River Chief")
        .pass_all()
        .pass_all();
    assert_eq!(s.st.zones.hands[A.index()].len(), 2);
    assert!(!forge_test_blockers(&grant.replace("Origin$ Battlefield", "Origin$ Hand")).is_empty());
    assert!(
        !forge_test_blockers(
            &grant.replace("Secondary$ True", "OptionalDecider$ You | Secondary$ True")
        )
        .is_empty()
    );
}
#[test]
fn unrelated_choosers_or_durations_are_rejected() {
    for bad in [
        OFFER.replace("RepeatPlayers$ Player", "RepeatPlayers$ Opponent"),
        OFFER.replace("MinAmount$ 0", "MinAmount$ 1"),
        OFFER.replace("Placer$ Controller", "Placer$ You"),
        OFFER.replace(
            "DefinedKW$ RememberedController.Opponent",
            "DefinedKW$ RememberedController",
        ),
        OFFER.replace("Duration$ UntilYourNextTurn", "Duration$ EndOfTurn"),
        OFFER.replace("ClearChosenCard$ True", "ClearChosenCard$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
