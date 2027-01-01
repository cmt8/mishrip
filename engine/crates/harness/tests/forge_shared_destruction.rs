//! D-2479. CR 101.4, 608.2b–e, 609.3, 704.4, 715.4, 702.143a.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const TALE: &str = "Test High Tide";
const SAGA:&str="Name:Test High Tide
ManaCost:0
Types:Enchantment Saga
K:Chapter:3:Study,Remove,Wash
SVar:Study:DB$ Draw | ValidTgts$ Opponent | Defined$ TargetedAndYou | NumCards$ 2 | SpellDescription$ Text.
SVar:Remove:DB$ ChangeZone | Origin$ Battlefield | Destination$ Exile | ValidTgts$ Artifact.OppCtrl | SpellDescription$ Text.
SVar:Wash:DB$ RepeatEach | RepeatPlayers$ Player | RepeatSubAbility$ Save | SubAbility$ Sweep | SpellDescription$ Text.
SVar:Save:DB$ ChooseCard | Defined$ Remembered | Choices$ Permanent.nonLand+RememberedPlayerCtrl | ChoiceTitle$ Preserve three | Amount$ 3 | Mandatory$ True | RememberChosen$ True
SVar:Sweep:DB$ DestroyAll | ValidCards$ Permanent.nonLand+!IsRemembered | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const SPELL: &str = "Test Charred Smoke";
const WAVE:&str="Name:Test Charred Smoke
ManaCost:R
Types:Sorcery
K:Foretell:R
A:SP$ DamageAll | ValidCards$ Creature | NumDmg$ 7 | SubAbility$ Choose | SpellDescription$ Text.
SVar:Choose:DB$ RepeatEach | RepeatPlayers$ Player.Opponent | RepeatSubAbility$ Mark | ConditionCheckSVar$ Check | SubAbility$ Erase
SVar:Mark:DB$ ChooseCard | Defined$ You | Choices$ Artifact.ControlledBy Remembered,Land.ControlledBy Remembered | Mandatory$ True | RememberChosen$ True
SVar:Erase:DB$ DestroyAll | ValidCards$ Permanent.IsRemembered | ConditionCheckSVar$ Check | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True | ClearChosenCard$ True
SVar:Check:Count$wasCastFromExile.1.0
Oracle:Text.\\nForetell {R}";
const REEF: &str = "Name:Test Stone Reef\nManaCost:2\nTypes:Artifact\nOracle:";
const STONE: &str = "Test Stone Reef";
const OTTER: &str = "Name:Test Floater\nManaCost:1\nTypes:Artifact Creature Otter\nPT:1/1\nK:Hexproof\nOracle:Hexproof";
const VEIL: &str = "Name:Test Tide Screen\nManaCost:0\nTypes:Instant\nA:SP$ Pump | Defined$ Player | KW$ Hexproof | SpellDescription$ Text.\nOracle:Text.";
fn setup() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[SAGA, WAVE, REEF, OTTER, VEIL], &[]),
        2479,
    );
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(A, Step::PrecombatMain);
    sc
}
#[test]
fn first_chapter_draws_require_a_still_legal_opponent() {
    for ward in [false, true] {
        let mut sc = setup();
        sc.card(A, Hand, TALE);
        sc.card(B, Hand, "Test Tide Screen");
        let mut s = Script::new(sc.build());
        s.cast(TALE).pay().pass_all().target_player(B);
        if ward {
            s.pass().cast("Test Tide Screen").pay().pass_all();
        }
        s.pass_all();
        for p in [A, B] {
            assert_eq!(s.st.player(p).drawn_this_turn, if ward { 0 } else { 2 });
        }
    }
}
#[test]
fn chapter_two_can_only_exile_the_opposing_artifact() {
    let mut sc = setup();
    sc.turn(A, Step::Draw);
    let saga = sc.card(A, Battlefield, TALE);
    sc.counters(saga, CounterKind::LORE, 1);
    let mine = sc.card(A, Battlefield, STONE);
    let theirs = sc.card(C, Battlefield, STONE);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.options().len(), 1);
    s.target_object(theirs).pass_all();
    assert!(s.find(C, Exile, STONE).is_some());
    assert_eq!(s.st.object(mine).zone, Battlefield);
}
#[test]
fn the_each_player_choice_is_public_and_independent_before_simultaneous_destruction() {
    let mut sc = setup();
    sc.turn(A, Step::Draw);
    let saga = sc.card(A, Battlefield, TALE);
    sc.counters(saga, CounterKind::LORE, 2);
    sc.cards(A, Battlefield, &[STONE; 3]);
    sc.cards(B, Battlefield, &[STONE; 4]);
    sc.cards(C, Battlefield, &[STONE; 2]);
    let land = sc.card(A, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(saga)).join(" ");
    assert!(text.contains("nonland permanents"), "{text}");
    s.pass_all().pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseSurvivors, A));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 3, max: 3 });
    assert_eq!(s.options().len(), 4);
    assert!(s.options().contains(&OptionDesc::Card { card: saga }));
    s.respond(Response::Pick(vec![0, 1, 2]));
    assert_eq!(s.who(), B);
    let public = player_view(&s.st, B).public_choices;
    assert_eq!(public.len(), 1);
    assert_eq!(public[0].1.len(), 3);
    assert_eq!(s.st.zones.list(Graveyard, A).len(), 0);
    s.respond(Response::Pick(vec![0, 1, 2]))
        .keep_graveyard_order();
    if s.kind() == ChoiceKind::ChooseSurvivors {
        s.respond(Response::Pick(vec![0, 1])).keep_graveyard_order();
    }
    assert_eq!(s.st.object(land).zone, Battlefield);
    assert_eq!(s.st.zones.list(Graveyard, B).len(), 1);
    assert_eq!(s.st.zones.list(Graveyard, C).len(), 0);
    assert!(s.find(A, Graveyard, TALE).is_some());
}
fn battlefield() -> Scenario {
    let mut sc = setup();
    sc.cards(A, Battlefield, &["Mountain"; 2]);
    sc.cards(B, Battlefield, &[STONE, "Test Floater"]);
    sc.cards(C, Battlefield, &[STONE, "Island"]);
    sc.card(A, Hand, SPELL);
    sc
}
#[test]
fn from_hand_only_the_damage_applies() {
    let mut s = Script::new(battlefield().build());
    s.cast(SPELL).pay().pass_all();
    assert!(s.find(B, Graveyard, "Test Floater").is_some());
    assert!(s.find(B, Battlefield, STONE).is_some() && s.find(C, Battlefield, "Island").is_some());
}
#[test]
fn from_exile_the_caster_chooses_for_each_opponent_including_a_lethally_damaged_creature() {
    let mut s = Script::new(battlefield().build());
    let spell = s.find(A, Hand, SPELL).unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("cast from exile") && text.contains("for each opponent"),
        "{text}"
    );
    s.pick(
        "foretell",
        |_, o| matches!(o,OptionDesc::Foretell{card} if *card==spell),
    )
    .pay();
    let id = *s.st.zones.exile.last().unwrap();
    for _ in 0..180 {
        if s.st.turn.active == A
            && s.st.turn.step == Step::PrecombatMain
            && s.has(|_, o| matches!(o,OptionDesc::CastWith{card,..} if *card==id))
        {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("unexpected {k:?}"),
        };
    }
    s.pick(
        "cast from exile",
        |_, o| matches!(o,OptionDesc::CastWith{card,..} if *card==id),
    )
    .pay()
    .pass_all();
    assert_eq!(s.who(), A);
    let otter = s.find(B, Battlefield, "Test Floater").unwrap();
    assert_eq!(s.st.object(otter).damage_marked, 7);
    assert!(s.options().contains(&OptionDesc::Card { card: otter }));
    let reef = s.find(B, Battlefield, STONE).unwrap();
    s.pick("destroy reef", |_, o| *o == OptionDesc::Card { card: reef });
    assert_eq!(s.who(), A);
    assert!(s.st.objects.contains_key(&reef));
    assert_eq!(player_view(&s.st, B).public_choices, [(A, vec![reef])]);
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    let island = s.find(C, Battlefield, "Island").unwrap();
    for g in [&mut s, &mut copy] {
        g.pick("destroy island", |_, o| {
            *o == OptionDesc::Card { card: island }
        })
        .keep_graveyard_order();
        assert!(g.find(B, Graveyard, STONE).is_some());
        assert!(g.find(C, Graveyard, "Island").is_some());
        assert!(g.find(C, Battlefield, STONE).is_some());
        assert!(g.find(B, Graveyard, "Test Floater").is_some());
    }
    assert_eq!(s.st.state_hash(), copy.st.state_hash());
}
#[test]
fn reject_mismatched_filters_conditions_and_chooser() {
    for (script, from, to) in [
        (SAGA, "nonLand+!IsRemembered", "!IsRemembered"),
        (SAGA, "Defined$ Remembered", "Defined$ You"),
        (WAVE, "Defined$ You", "Defined$ Remembered"),
        (
            WAVE,
            "ConditionCheckSVar$ Check | SubAbility$ Clear",
            "ConditionCheckSVar$ Other | SubAbility$ Clear",
        ),
        (WAVE, "ClearChosenCard$ True", "ClearChosenCard$ False"),
    ] {
        assert!(
            !forge_test_blockers(&script.replace(from, to)).is_empty(),
            "{from}"
        );
    }
}
