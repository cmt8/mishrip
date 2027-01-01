//! D-494. Per-category library choices and optional taxed spell copies.
//! See docs/rules-notes/d494-dig-groups.md.
use card_model::{CardType, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response,
    client::{EventView, Seat},
    player_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const STONE: &str = "Name:Test Echo Stone\nManaCost:3\nTypes:Artifact\n\
T:Mode$ SpellCast | ValidActivatingPlayer$ Opponent | ValidCard$ Instant,Sorcery | TriggerZones$ Battlefield | Execute$ Echo | TriggerDescription$ Text.\n\
SVar:Echo:DB$ CopySpellAbility | Defined$ TriggeredSpellAbility | Controller$ You | UnlessCost$ 2 | UnlessPayer$ TriggeredActivator | Optional$ True | MayChooseTarget$ True\n\
AlternateMode:Modal\nOracle:Whenever an opponent casts an instant or sorcery spell, they may pay {2}. If they don't, you may copy that spell. You may choose new targets for the copy.\n\nALTERNATE\n\nName:Test Walk Home\nManaCost:0\nTypes:Sorcery\n\
A:SP$ DigMultiple | Defined$ Player | DigNum$ 3 | Optional$ True | ChangeValid$ Land,Spell.!Aura | RestRandomOrder$ True | SubAbility$ Heal | SpellDescription$ Text.\n\
SVar:Heal:DB$ GainLife | Defined$ Player | LifeAmount$ 2\nOracle:Each player looks at the top three cards of their library and may reveal a land card and/or an instant or sorcery card. Put the rest on the bottom in a random order. Each player gains 2 life.";
const SHINE: &str = "Name:Test Shine\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | ValidTgts$ Player | LifeAmount$ 5 | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Flare\nManaCost:1\nTypes:Enchantment Creature Bird\nPT:1/2\nOracle:";
const WARD: &str = "Name:Test Fire Ward\nManaCost:2\nTypes:Enchantment\nOracle:";
const FIND: &str = "Name:Test Dawn\nManaCost:0\nTypes:Sorcery\n\
A:SP$ DigMultiple | DigNum$ 4 | Reveal$ True | ChangeValid$ Creature,Enchantment | DestinationZone2$ Graveyard | Optional$ True | SpellDescription$ Text.\nOracle:Reveal the top four cards of your library. You may put a creature card and/or an enchantment card into your hand. Put the rest into your graveyard.";

fn scene(extra: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[STONE, SHINE, BIRD, WARD, extra], &[]),
        494,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 6);
    }
    sc
}

fn pick(s: &mut Script, id: ObjectId) {
    s.pick("card", |_, o| *o == OptionDesc::Card { card: id })
        .keep_graveyard_order();
}
fn no(s: &mut Script) {
    s.respond(Response::Pick(vec![]));
}

#[test]
fn everyone_chooses_from_their_own_group_before_any_cards_are_shown() {
    let mut sc = scene(FIND);
    sc.card(A, Hand, "Test Echo Stone");
    let a = sc.cards(A, Library, &["Test Shine", "Test Flare", "Island"]);
    let b = sc.cards(B, Library, &["Mountain", "Test Shine", "Test Shine"]);
    let c = sc.cards(C, Library, &["Test Flare"; 3]);
    let initial = sc.build();
    let mut s = Script::new(initial.clone());
    s.cast_face("Test Walk Home").pass_all();
    assert_eq!(
        (s.who(), s.kind()),
        (A, ChoiceKind::TakeRevealedType(CardType::Land))
    );
    assert_eq!(player_view(&s.st, A).revealed.len(), 3);
    assert!(player_view(&s.st, B).revealed.is_empty());
    pick(&mut s, a[2]);
    pick(&mut s, a[0]);
    assert_eq!(s.who(), B);
    no(&mut s);
    assert_eq!(s.options().len(), 2);
    pick(&mut s, b[2]);
    assert_eq!(s.who(), C);
    assert!(s.options().is_empty());
    no(&mut s);
    assert!(s.options().is_empty());
    assert!(s.st.zones.hands.iter().all(Vec::is_empty));
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 0);
    let told = EventView::new(&initial, Seat::Spectator).redact(&s.events);
    assert!(!told.iter().any(|e|matches!(e,Event::Identified{object,..} if a.contains(object)||b.contains(object)||c.contains(object))));
    let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mark = s.events.len();
    for game in [&mut s, &mut loaded] {
        no(game);
        assert_eq!(
            game.st.zones.hands.iter().map(Vec::len).collect::<Vec<_>>(),
            [2, 1, 0]
        );
        assert!(game.find(A, Hand, "Island").is_some());
        assert!(game.find(B, Hand, "Test Shine").is_some());
        for p in [A, B, C] {
            assert_eq!(game.st.player(p).life, 42);
        }
        assert!(game.st.stack.is_empty());
    }
    assert_eq!(s.count(|e| matches!(e, Event::Revealed { .. })), 2);
    assert_eq!(s.st.state_hash(), loaded.st.state_hash());
    assert_eq!(&s.events[mark..], loaded.events);
}

#[test]
fn optional_categories_cannot_take_the_same_card_twice() {
    for take_first in [true, false] {
        let mut sc = scene(FIND);
        sc.card(A, Hand, "Test Dawn");
        let ids = sc.cards(
            A,
            Library,
            &["Test Flare", "Test Fire Ward", "Test Shine", "Plains"],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Dawn").pass_all();
        assert_eq!(s.options(), [OptionDesc::Card { card: ids[0] }]);
        if take_first {
            pick(&mut s, ids[0]);
        } else {
            no(&mut s);
        }
        assert_eq!(
            s.kind(),
            ChoiceKind::TakeRevealedType(CardType::Enchantment)
        );
        if take_first {
            assert_eq!(s.options(), [OptionDesc::Card { card: ids[1] }]);
        }
        pick(&mut s, ids[usize::from(take_first)]);
        assert!(s.find(A, Hand, "Test Flare").is_some());
        assert_eq!(s.st.zones.hands[0].len(), 1 + usize::from(take_first));
        assert_eq!(s.st.zones.graveyards[0].len(), 4 - usize::from(take_first));
    }
}

fn casting(lands: usize, who: PlayerId) -> Script {
    let mut sc = scene(FIND);
    sc.turn(who, Step::PrecombatMain);
    sc.card(B, Battlefield, "Test Echo Stone");
    sc.cards(who, Battlefield, &vec!["Forest"; lands]);
    sc.card(who, Hand, "Test Shine");
    let mut s = Script::new(sc.build());
    s.cast("Test Shine").target_player(C).pass_all();
    s
}

#[test]
fn the_caster_can_pay_before_the_other_player_is_offered_a_copy() {
    let mut s = casting(2, A);
    assert_eq!((s.who(), s.kind()), (A, ChoiceKind::PayUnlessCost));
    s.pick("pay", |_, o| matches!(o, OptionDesc::Accept))
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(C).life, 45);
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 0);

    let mut s = casting(2, C);
    assert_eq!((s.who(), s.kind()), (C, ChoiceKind::PayUnlessCost));
    s.pick("decline", |_, o| matches!(o, OptionDesc::Decline));
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::MayAbility));
    s.pick("copy", |_, o| matches!(o, OptionDesc::Accept));
    assert_eq!(s.who(), B);
    s.target_player(A).pass_all().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
    assert_eq!(s.st.player(A).life, 45);
    assert_eq!(s.st.player(C).life, 45);
}

#[test]
fn no_mana_still_allows_declining_and_your_own_spell_never_triggers() {
    let mut s = casting(1, A);
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::MayAbility));
    s.pick("decline", |_, o| matches!(o, OptionDesc::Decline))
        .pass_all();
    assert_eq!(s.st.player(C).life, 45);
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 0);
    let own = casting(2, B);
    assert!(own.st.stack.is_empty());
    assert_eq!(own.st.player(C).life, 45);
}

#[test]
fn text_and_blockers_distinguish_separate_groups_from_unrestricted_digs() {
    let sc = scene(FIND);
    let cat = &sc.st.catalog;
    let id = cat.find("Test Echo Stone").unwrap();
    let front = rules_text(cat.get(id)).join(" / ");
    assert!(
        front.contains("that player may pay {2}. If they don't, you may copy that spell. You may choose new targets for the copy."),
        "{front}"
    );
    let back = rules_text(cat.get(cat.face(id, 1))).join(" / ");
    assert!(
        back.contains("Each player looks")
            && back.contains("a land card and/or an instant or sorcery card")
            && back.contains("random order"),
        "{back}"
    );
    for (before, after) in [
        ("Land,Spell.!Aura", "Land,Land"),
        ("Land,Spell.!Aura", "Land,Card.Self"),
        ("DigNum$ 3", "DigNum$ 3 | Tapped$ True"),
        ("RestRandomOrder$ True", "RestRandomOrder$ False"),
        (
            "Optional$ True | ChangeValid",
            "Optional$ False | ChangeValid",
        ),
        ("UnlessPayer$ TriggeredActivator", "UnlessPayer$ You"),
        (
            "Optional$ True | MayChooseTarget",
            "Optional$ Maybe | MayChooseTarget",
        ),
    ] {
        assert!(
            !forge_test_blockers(&STONE.replace(before, after)).is_empty(),
            "{before} -> {after}"
        );
    }
}

#[test]
fn an_untargeted_copy_trigger_can_use_the_countered_spell() {
    let counter = "Name:Test Cut Short\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = scene(counter);
    sc.card(A, Hand, "Test Shine");
    sc.card(B, Battlefield, "Test Echo Stone");
    sc.card(B, Hand, "Test Cut Short");
    let mut s = Script::new(sc.build());
    s.cast("Test Shine").target_player(A);
    let spell = s.st.stack[0].id;
    s.pass()
        .cast("Test Cut Short")
        .target_object(spell)
        .pass_all();
    assert!(!s.st.objects.contains_key(&spell));
    s.pass_all();
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::MayAbility));
    s.pick("copy", |_, o| matches!(o, OptionDesc::Accept))
        .target_player(C)
        .pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::CopiedOnStack { .. })), 1);
    assert_eq!(s.st.player(C).life, 45);
    assert_eq!(s.st.player(A).life, 40);
}

#[test]
fn private_declines_never_disclose_matches_and_the_player_orders_the_rest() {
    let find = "Name:Test Quiet Parade\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ DigMultiple | DigNum$ 3 | ChangeValid$ Card.Bird,Card.Cat | Optional$ True | SpellDescription$ Text.\n\
        Oracle:Look at the top three cards. You may reveal a Bird card and/or a Cat card. Put the rest on the bottom in any order.";
    let mut traces = Vec::new();
    for name in ["Test Flare", "Forest"] {
        let mut sc = scene(find);
        sc.card(A, Hand, "Test Quiet Parade");
        let ids = sc.cards(A, Library, &["Test Shine", name, "Plains"]);
        let start = sc.build();
        let mut s = Script::new(start.clone());
        s.cast("Test Quiet Parade").pass_all();
        let view1 = player_view(&s.st, B);
        assert_eq!(s.options().len(), usize::from(name == "Test Flare"));
        no(&mut s);
        let view2 = player_view(&s.st, B);
        assert!(s.options().is_empty());
        no(&mut s);
        assert_eq!(s.kind(), ChoiceKind::OrderBottom);
        s.respond(Response::Order(vec![2, 0, 1]));
        assert!(
            s.st.zones.list(Library, A)[..3]
                .iter()
                .all(|id| ids.contains(id))
        );
        traces.push((
            view1,
            view2,
            EventView::new(&start, Seat::Spectator).redact(&s.events),
        ));
    }
    assert_eq!(traces[0], traces[1]);
}

#[test]
fn simultaneous_battlefield_choices_skip_missing_categories_on_a_public_reveal() {
    let find = "Name:Test Great Escape\nManaCost:0\nTypes:Sorcery\n\
        A:SP$ DigMultiple | DigNum$ 3 | ChangeValid$ Creature,Land | Optional$ True | Reveal$ True | DestinationZone$ Battlefield | RestRandomOrder$ True | SpellDescription$ Text.\n\
        Oracle:Reveal the top three cards. You may put a creature and/or a land onto the battlefield. Put the rest on the bottom in a random order.";
    for name in ["Test Flare", "Test Shine"] {
        let mut sc = scene(find);
        sc.card(A, Hand, "Test Great Escape");
        let ids = sc.cards(A, Library, &[name, "Island", "Test Shine"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Great Escape").pass_all();
        if name == "Test Flare" {
            pick(&mut s, ids[0]);
        }
        assert_eq!(s.kind(), ChoiceKind::TakeRevealedType(CardType::Land));
        assert!(s.st.zones.battlefield.is_empty());
        pick(&mut s, ids[1]);
        assert!(s.find(A, Battlefield, "Island").is_some());
        assert_eq!(s.find(A, Battlefield, name).is_some(), name == "Test Flare");
        assert!(s.st.stack.is_empty());
    }
}
