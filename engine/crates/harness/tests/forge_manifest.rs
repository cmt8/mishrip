//! D-209. CR 701.40, 701.58, 701.62. Invented cards only.
use card_model::{CardDefId, CardType, CounterKind, FaceDown, TurnUpKind};
use engine_core::client::{EventView, Seat};
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone::*;
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, seat_view,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

const LOOK: &str = "Name:Test Strange Dream\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ ManifestDread | SpellDescription$ Text.\nOracle:Text.";
const MAKE: &str = "Name:Test Summon Mist\nManaCost:0\nTypes:Instant\n\
 A:SP$ Manifest | SpellDescription$ Text.\nOracle:Text.";
const PAIR: &str = "Name:Test Twin Mist\nManaCost:0\nTypes:Instant\n\
 A:SP$ Manifest | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const CLOAK: &str = "Name:Test Veil\nManaCost:0\nTypes:Instant\n\
 A:SP$ Cloak | Defined$ TopOfLibrary | SpellDescription$ Text.\nOracle:Text.";
const COAT: &str = "Name:Test Coat\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ Cloak | Choices$ Card.YouCtrl | SpellDescription$ Text.\nOracle:Text.";
const HAND: &str = "Name:Test Palm\nManaCost:0\nTypes:Instant\n\
 A:SP$ Manifest | Choices$ Card.YouCtrl | ChoiceZone$ Hand | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str = "Name:Test Pale Gull\nManaCost:U\nTypes:Creature Bird\nPT:3/4\nK:Megamorph:2\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Wake | TriggerDescription$ Text.\n\
 SVar:Wake:DB$ GainLife | LifeAmount$ 7\nOracle:Text.";
const LIFT: &str = "Name:Test Updraft\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.\nOracle:Text.";
const SHIFT: &str = "Name:Test Mist Prison\nManaCost:0\nTypes:Instant\n\
 A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Exile | SubAbility$ Fog | SpellDescription$ Text.\n\
 SVar:Fog:DB$ Manifest | DefinedPlayer$ TargetedController\nOracle:Text.";
const REMOVE: &str = "Name:Test Dark Premonition\nManaCost:0\nTypes:Instant\n\
 A:SP$ Destroy | ValidTgts$ Creature | SubAbility$ Fog | SpellDescription$ Text.\n\
 SVar:Fog:DB$ ManifestDread | DefinedPlayer$ TargetedController\nOracle:Text.";
const PARRY: &str = "Name:Test Delusion\nManaCost:0\nTypes:Instant\n\
 A:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SubAbility$ Fog | SpellDescription$ Text.\n\
 SVar:Fog:DB$ ManifestDread | DefinedPlayer$ TargetedController\nOracle:Text.";

fn setup(other: &[&str]) -> Scenario {
    let mut all = vec![
        LOOK, MAKE, PAIR, CLOAK, COAT, HAND, BIRD, LIFT, SHIFT, REMOVE, PARRY,
    ];
    all.extend_from_slice(other);
    let mut sc = Scenario::new(GameConfig::commander(2), forge_test_catalog(&all, &[]), 209);
    sc.turn(P, Step::PrecombatMain);
    sc
}

fn down(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|id| s.st.object(*id).face_down.is_some())
        .collect()
}

fn options(s: &Script, id: ObjectId) -> Vec<TurnUpKind> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::TurnFaceUp { object, kind, .. } if *object == id => Some(*kind),
            _ => None,
        })
        .collect()
}

fn turn(s: &mut Script, id: ObjectId, method: TurnUpKind) {
    s.pick(
        "turn up",
        |_, o| matches!(o,OptionDesc::TurnFaceUp{object,kind,..} if *object==id && *kind==method),
    )
    .pay();
}

#[test]
fn look_is_private_resume_the_choice_and_move_the_other_card_last() {
    // CR 701.62a–b. Choosing the second card leaves the top card for the graveyard.
    let mut sc = setup(&[]);
    sc.card(P, Hand, "Test Strange Dream");
    let bird = sc.card(P, Library, "Test Pale Gull");
    let other = sc.card(P, Library, "Forest");
    sc.card(P, Battlefield, "Island");
    let st = sc.build();
    let gull = st.object(bird).card;
    let mut public = EventView::new(&st, Seat::Spectator);
    let mut opponent = EventView::new(&st, Seat::Player(Q));
    let mut s = Script::new(st);
    s.cast("Test Strange Dream").pay().pass_all();
    assert_eq!(s.kind(), ChoiceKind::ChooseCards);
    assert_eq!(s.who(), P);
    assert_eq!(seat_view(&s.st, Seat::Player(P)).revealed.len(), 2);
    for seat in [Seat::Spectator, Seat::Player(Q)] {
        let v = seat_view(&s.st, seat);
        assert!(v.revealed.is_empty() && v.decision.is_none());
    }
    let mut resumed = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut resumed] {
        game.pick(
            "second",
            |_, o| matches!(o,OptionDesc::Card{card} if *card==bird),
        );
        assert!(game.st.stack.is_empty());
        assert_eq!(game.st.player(P).life, 40);
        assert!(game.find(P, Graveyard, "Forest").is_some());
    }
    let id = down(&s)[0];
    assert_eq!(down(&resumed), [id]);
    assert_eq!(s.st.object(id).face_down, Some(FaceDown::Manifest));
    assert_eq!(s.st.object(id).card, gull);
    let idx = |test: &dyn Fn(&Event) -> bool| s.events.iter().position(test).unwrap();
    assert!(
        idx(&|e| matches!(e,Event::ZoneChange{old,to:Battlefield,..} if *old==bird))
            < idx(&|e| matches!(e,Event::ZoneChange{old,to:Graveyard,..} if *old==other))
    );
    assert!(
        idx(&|e| matches!(e,Event::ZoneChange{old,to:Graveyard,..} if *old==other))
            < idx(&|e| matches!(e, Event::ManifestedDread { player: P }))
    );
    let events = public.redact(&s.events);
    assert_eq!(opponent.redact(&s.events), events);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e,Event::Identified{card,..} if *card==gull))
    );
    assert!(events.iter().any(|e|matches!(e,Event::Identified{object,card,..} if *object==id && *card==CardDefId::FACE_DOWN)));
    assert_eq!(options(&s, id), [TurnUpKind::ManaCost]);
    let at = s.events.len();
    turn(&mut s, id, TurnUpKind::ManaCost);
    let reveal = public.redact(&s.events[at..]);
    assert!(
        reveal
            .iter()
            .position(
                |e| matches!(e,Event::Identified{object,card,..} if *object==id && *card==gull)
            )
            .unwrap()
            < reveal
                .iter()
                .position(|e| matches!(e,Event::TurnUpCost{object,..} if *object==id))
                .unwrap()
    );
    assert_eq!(s.name(id), "Test Pale Gull");
    assert_eq!(s.st.player(P).life, 40);
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
}

#[test]
fn dread_completes_with_zero_or_one_cards_without_drawing_or_milling() {
    for n in 0..=1 {
        let mut sc = setup(&[]);
        sc.library(P, "Forest", n);
        sc.card(P, Hand, "Test Strange Dream");
        let mut s = Script::new(sc.build());
        s.cast("Test Strange Dream").pay().pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::ManifestedDread { player: P })),
            1
        );
        assert_eq!(down(&s).len(), n);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.zones.graveyards[P.index()].len(), 1);
    }
}

#[test]
fn one_at_a_time_even_when_the_card_is_a_land_or_spell() {
    let mut sc = setup(&[]);
    sc.card(P, Hand, "Test Twin Mist");
    let spell = sc.card(P, Library, "Test Updraft");
    let land = sc.card(P, Library, "Island");
    let mut s = Script::new(sc.build());
    s.cast("Test Twin Mist").pay().pass_all();
    let ids = down(&s);
    assert_eq!(ids.len(), 2);
    let order: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::FaceDown { object, .. } => Some((*object, false)),
            Event::ZoneChange {
                old,
                to: Battlefield,
                ..
            } => Some((*old, true)),
            _ => None,
        })
        .collect();
    assert_eq!(
        order,
        [(land, false), (land, true), (spell, false), (spell, true)]
    );
    for id in ids {
        let c = chars(&s.st, id);
        assert!(c.is(CardType::Creature) && !c.is(CardType::Land));
        assert!(c.name.is_empty() && c.abilities.is_empty());
        assert_eq!(
            (c.power, c.toughness, c.mana_value()),
            (Some(2), Some(2), 0)
        );
        assert!(options(&s, id).is_empty());
    }
    assert_eq!(
        s.count(|e| matches!(e, Event::LookedAt { .. } | Event::Revealed { .. })),
        0
    );
}

#[test]
fn cloak_gets_ward_and_two_separate_ways_to_turn_up() {
    for method in [TurnUpKind::Megamorph, TurnUpKind::ManaCost] {
        let mut sc = setup(&[]);
        sc.card(P, Hand, "Test Veil");
        sc.card(P, Library, "Test Pale Gull");
        sc.cards(P, Battlefield, &["Island"; 2]);
        sc.card(Q, Hand, "Test Updraft");
        let mut s = Script::new(sc.build());
        s.cast("Test Veil").pay().pass_all();
        let id = down(&s)[0];
        assert_eq!(s.st.object(id).face_down, Some(FaceDown::Cloak));
        assert_eq!(
            options(&s, id),
            [TurnUpKind::ManaCost, TurnUpKind::Megamorph]
        );
        let c = chars(&s.st, id);
        assert_eq!(c.abilities.len(), 1);
        assert_eq!(c.abilities[0].card, CardDefId::DISGUISED);
        s.pass().cast("Test Updraft").target_object(id).pay();
        assert_eq!(s.st.stack.len(), 2);
        s.pass_all();
        assert!(s.st.stack.is_empty() && s.st.still_there(id));
        turn(&mut s, id, method);
        assert_eq!(
            s.st.object(id).counters_of(CounterKind::PlusOne),
            u32::from(method == TurnUpKind::Megamorph)
        );
        assert_eq!(s.st.player(P).life, 40);
        assert_eq!(
            s.count(|e| matches!(e,Event::TurnedFaceUp{object} if *object==id)),
            1
        );
    }
}

#[test]
fn only_the_controller_picks_from_hand_and_the_other_card_stays_hidden() {
    for (spell, how) in [
        ("Test Palm", FaceDown::Manifest),
        ("Test Coat", FaceDown::Cloak),
    ] {
        let mut all = Vec::new();
        for name in ["Island", "Test Pale Gull"] {
            let mut sc = setup(&[]);
            sc.card(P, Hand, spell);
            let chosen = sc.card(P, Hand, name);
            let kept = sc.card(P, Hand, "Forest");
            let st = sc.build();
            let mut ev = EventView::new(&st, Seat::Player(Q));
            let mut s = Script::new(st);
            s.cast(spell).pay().pass_all();
            assert_eq!(s.kind(), ChoiceKind::ChooseCards);
            assert_eq!(s.options().len(), 2);
            assert!(seat_view(&s.st, Seat::Player(Q)).decision.is_none());
            s.pick(
                "chosen",
                |_, o| matches!(o,OptionDesc::Card{card} if *card==chosen),
            );
            assert_eq!(s.st.zones.hands[P.index()], [kept]);
            assert_eq!(s.st.object(down(&s)[0]).face_down, Some(how));
            all.push((seat_view(&s.st, Seat::Player(Q)), ev.redact(&s.events)));
        }
        assert_eq!(all[0], all[1]);
    }
}

#[test]
fn the_departed_creatures_controller_does_the_looking_and_choosing() {
    for (spell, dread) in [("Test Mist Prison", false), ("Test Dark Premonition", true)] {
        let mut sc = setup(&[]);
        let doomed = sc.card(Q, Battlefield, "Test Pale Gull");
        sc.card(P, Hand, spell);
        sc.card(P, Library, "Forest");
        sc.cards(Q, Library, &["Island", "Test Pale Gull"]);
        let mut s = Script::new(sc.build());
        s.cast(spell).target_object(doomed).pay().pass_all();
        if dread {
            assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, Q));
            assert!(seat_view(&s.st, Seat::Player(P)).revealed.is_empty());
            assert_eq!(seat_view(&s.st, Seat::Player(Q)).revealed.len(), 2);
            s.respond(Response::Pick(vec![0]));
        }
        assert!(!s.st.still_there(doomed));
        let id = down(&s)[0];
        assert_eq!(chars(&s.st, id).controller, Q);
        assert_eq!(s.st.object(id).owner, Q);
        assert_eq!(s.st.zones.libraries[P.index()].len(), 1);
        assert_eq!(s.st.zones.libraries[Q.index()].len(), usize::from(!dread));
    }
}

#[test]
fn the_countered_spells_controller_manifests_dread() {
    let mut sc = setup(&[]);
    sc.card(P, Hand, "Test Summon Mist");
    sc.card(Q, Hand, "Test Delusion");
    sc.cards(P, Library, &["Forest", "Island"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Summon Mist")
        .pay()
        .pass()
        .cast("Test Delusion")
        .target("Test Summon Mist")
        .pay()
        .pass_all();
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, P));
    s.respond(Response::Pick(vec![0]));
    assert_eq!(down(&s).len(), 1);
    assert_eq!(
        s.count(|e| matches!(e, Event::ManifestedDread { player: P })),
        1
    );
    assert!(s.st.stack.is_empty());
}

#[test]
fn removing_abilities_only_removes_the_keyword_route() {
    const FIELD: &str = "Name:Test Quiet Mist\nManaCost:1\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature | RemoveAllAbilities$ True | Description$ Text.\nOracle:Text.";
    let mut sc = setup(&[FIELD]);
    sc.card(P, Hand, "Test Summon Mist");
    sc.card(P, Library, "Test Pale Gull");
    sc.cards(P, Battlefield, &["Island", "Island", "Test Quiet Mist"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Summon Mist").pay().pass_all();
    let id = down(&s)[0];
    assert_eq!(options(&s, id), [TurnUpKind::ManaCost]);
    turn(&mut s, id, TurnUpKind::ManaCost);
    assert_eq!(chars(&s.st, id).power, Some(3));
    assert!(chars(&s.st, id).abilities.is_empty());
}

#[test]
fn x_is_zero_and_a_double_faced_card_turns_to_its_front() {
    const X: &str = "Name:Test Variable\nManaCost:X U\nTypes:Creature Fish\nPT:2/3\nOracle:";
    const TWO: &str = "Name:Test Morning\nManaCost:U\nTypes:Creature Elf\nPT:1/2\n\
        AlternateMode:DoubleFaced\nOracle:\n\nALTERNATE\n\n\
        Name:Test Midnight\nManaCost:no cost\nTypes:Creature Wolf\nPT:6/6\nOracle:";
    for (script, name) in [(X, "Test Variable"), (TWO, "Test Morning")] {
        let mut sc = setup(&[script]);
        sc.card(P, Hand, "Test Summon Mist");
        sc.card(P, Library, name);
        sc.card(P, Battlefield, "Island");
        let mut s = Script::new(sc.build());
        s.cast("Test Summon Mist").pay().pass_all();
        let id = down(&s)[0];
        assert!(s.has(|_,o|matches!(o,OptionDesc::TurnFaceUp{object,cost,..} if *object==id && cost.mana_value()==1 && !cost.has_x())));
        turn(&mut s, id, TurnUpKind::ManaCost);
        assert_eq!(s.name(id), name);
        assert_eq!(s.st.object(id).face, 0);
        assert_eq!(s.kind(), ChoiceKind::Priority);
    }
}

#[test]
fn never_guess_a_card_pool_a_player_or_follow_on_effect() {
    for tail in [
        "Choices$ Creature.YouCtrl",
        "ChoiceZone$ Graveyard",
        "Defined$ Remembered",
        "DefinedPlayer$ TargetedController",
        "RememberManifested$ True",
        "Tapped$ True",
        "Shuffle$ True",
        "ValidTgts$ Player",
        "Choices$ Card.YouCtrl | Amount$ 2",
    ] {
        let text = MAKE.replace("Manifest |", &format!("Manifest | {tail} |"));
        assert!(!forge_test_blockers(&text).is_empty(), "{tail}");
    }
    for tail in ["Amount$ 3", "Defined$ You", "Choices$ Card.YouCtrl"] {
        let text = LOOK.replace("ManifestDread |", &format!("ManifestDread | {tail} |"));
        assert!(!forge_test_blockers(&text).is_empty(), "{tail}");
    }
}

#[test]
fn entry_uses_only_the_face_down_characteristics_and_redacts_the_old_id() {
    const RIOT: &str =
        "Name:Test Angry Gull\nManaCost:U\nTypes:Creature Bird\nPT:4/5\nK:Riot\nOracle:Riot";
    const GRANT: &str = "Name:Test Drums\nManaCost:1\nTypes:Enchantment\n\
        S:Mode$ Continuous | Affected$ Creature.!token+YouCtrl | AddKeyword$ Riot | Description$ Text.\nOracle:Text.";
    const AURA: &str = "Name:Test Soaring\nManaCost:U\nTypes:Enchantment Aura\nK:Enchant:Creature\n\
        S:Mode$ Continuous | AffectedDefined$ Enchanted | AddPower$ 2 | Description$ Text.\nOracle:Text.";
    for card in ["Test Angry Gull", "Test Soaring"] {
        for grant in [false, true] {
            let mut sc = setup(&[RIOT, GRANT, AURA]);
            if grant {
                sc.card(P, Battlefield, "Test Drums");
            }
            let old = sc.card(P, Library, card);
            sc.card(P, Hand, "Test Summon Mist");
            let mut s = Script::new(sc.build());
            s.cast("Test Summon Mist").pay().pass_all();
            if grant {
                assert!(matches!(s.kind(), ChoiceKind::AsEnters { .. }));
                let spectator = seat_view(&s.st, Seat::Spectator);
                assert!(
                    !matches!(spectator.waiting,Some((_,ChoiceKind::AsEnters{object,..})) if object==old)
                );
                let mut loaded = Script::new(load_json(&save_json(&s.st)).unwrap());
                loaded.respond(Response::Pick(vec![0]));
                s.respond(Response::Pick(vec![0]));
                assert_eq!(down(&loaded), down(&s));
            }
            assert_eq!(s.kind(), ChoiceKind::Priority);
            let id = down(&s)[0];
            assert_eq!(
                s.st.object(id).counters_of(CounterKind::PlusOne),
                u32::from(grant)
            );
            assert!(s.st.object(id).attached_to.is_none());
        }
    }
}

// D-223. CR 708.8. These effects don't pay any turn-up cost.
const EXPOSE: &str = "Name:Test Clear Skies\nManaCost:0\nTypes:Instant\n\
 A:SP$ SetState | Mode$ TurnFaceUp | ValidTgts$ Creature.faceDown | SpellDescription$ Text.\nOracle:Text.";
const REVEAL: &str = "Name:Test Discovery\nManaCost:0\nTypes:Instant\n\
 A:SP$ SetState | Mode$ TurnFaceUp | ValidTgts$ Card.faceDown | RevealFirst$ True | Optional$ True | ValidNewFace$ Creature | SpellDescription$ Text.\nOracle:Reveal a target.";
const CHOOSE: &str = "Name:Test Sunbeam\nManaCost:0\nTypes:Instant\n\
 A:SP$ SetState | Mode$ TurnFaceUp | Choices$ Permanent.faceDown+YouCtrl | Optional$ True | ChoiceTitle$ Select one | SpellDescription$ Text.\nOracle:Text.";
const WATCH: &str = "Name:Test Reception\nManaCost:1\nTypes:Enchantment\n\
 T:Mode$ TurnFaceUp | ValidCard$ Permanent.YouCtrl | TriggerZones$ Battlefield | Execute$ Heal | TriggerDescription$ Text.\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 1\nOracle:Text.";
const BOOST: &str = "Name:Test Veil Bonus\nManaCost:1\nTypes:Enchantment\n\
 S:Mode$ Continuous | Affected$ Creature.faceDown+YouCtrl | AddPower$ 1 | AddToughness$ 1 | Description$ Text.\nOracle:Text.";

#[test]
fn a_copy_is_face_up_and_a_turn_by_effect_never_pays_megamorph() {
    const COPY: &str = "Name:Test Echo Mist\nManaCost:0\nTypes:Instant\n\
        A:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    let mut sc = setup(&[EXPOSE, COPY, WATCH, BOOST]);
    sc.cards(P, Battlefield, &["Test Veil Bonus", "Test Reception"]);
    sc.cards(
        P,
        Hand,
        &["Test Clear Skies", "Test Echo Mist", "Test Summon Mist"],
    );
    sc.card(P, Library, "Test Pale Gull");
    let mut s = Script::new(sc.build());
    assert!(!s.can_cast("Test Clear Skies"));
    s.cast("Test Summon Mist").pay().pass_all();
    let id = down(&s)[0];
    assert_eq!(chars(&s.st, id).power, Some(3));
    s.cast("Test Echo Mist").target_object(id).pay().pass_all();
    let token = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&o| s.st.object(o).is_token)
        .unwrap();
    let c = chars(&s.st, token);
    assert!(c.name.is_empty() && !c.is_face_down);
    assert_eq!(c.power, Some(2));
    s.cast("Test Clear Skies");
    assert_eq!(s.options().len(), 1);
    s.target_object(id).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    assert_eq!(s.name(id), "Test Pale Gull");
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 0);
    assert_eq!(chars(&s.st, id).power, Some(3));
    s.pass_all();
    assert_eq!(s.st.player(P).life, 41);
}

#[test]
fn an_instant_stays_face_down_and_reveals_without_triggering() {
    let mut sc = setup(&[EXPOSE, WATCH]);
    sc.card(P, Battlefield, "Test Reception");
    sc.cards(P, Hand, &["Test Clear Skies", "Test Summon Mist"]);
    sc.card(P, Library, "Test Updraft");
    let st = sc.build();
    let mut ev = EventView::new(&st, Seat::Spectator);
    let mut s = Script::new(st);
    s.cast("Test Summon Mist").pay().pass_all();
    let id = down(&s)[0];
    let card_id = s.st.object(id).card;
    s.cast("Test Clear Skies")
        .target_object(id)
        .pay()
        .pass_all();
    assert_eq!(down(&s), [id]);
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::TurnedFaceUp { .. })), 0);
    assert_eq!(
        s.count(|e| matches!(e,Event::Revealed{cards,..} if cards==&[id])),
        1
    );
    assert!(
        ev.redact(&s.events).iter().any(
            |e| matches!(e,Event::Identified{object,card,..} if *object==id && *card==card_id)
        )
    );
}

#[test]
fn expose_rechecks_the_status_after_an_earlier_turn_up() {
    let mut sc = setup(&[EXPOSE]);
    sc.cards(P, Hand, &["Test Clear Skies", "Test Summon Mist"]);
    sc.card(P, Library, "Test Pale Gull");
    sc.card(P, Battlefield, "Island");
    let mut s = Script::new(sc.build());
    s.cast("Test Summon Mist").pay().pass_all();
    let id = down(&s)[0];
    s.cast("Test Clear Skies").target_object(id).pay();
    turn(&mut s, id, TurnUpKind::ManaCost);
    s.pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.count(|e| matches!(e, Event::TurnedFaceUp { .. })), 1);
    assert_eq!(s.count(|e| matches!(e, Event::Fizzled { .. })), 1);
}

#[test]
fn reveal_the_card_before_the_creature_only_decision() {
    for (name, accept) in [
        ("Test Pale Gull", true),
        ("Test Pale Gull", false),
        ("Island", false),
        ("Test Updraft", false),
    ] {
        let mut sc = setup(&[REVEAL]);
        sc.cards(P, Hand, &["Test Discovery", "Test Summon Mist"]);
        sc.card(P, Library, name);
        let mut s = Script::new(sc.build());
        s.cast("Test Summon Mist").pay().pass_all();
        let id = down(&s)[0];
        s.cast("Test Discovery").target_object(id).pay().pass_all();
        assert_eq!(
            s.count(|e| matches!(e,Event::Revealed{cards,..} if cards==&[id])),
            1
        );
        if name == "Test Pale Gull" {
            assert_eq!(s.kind(), ChoiceKind::MayAbility);
            assert_eq!(s.st.object(id).face_down, Some(FaceDown::Manifest));
            s.respond(Response::Pick(vec![usize::from(!accept)]));
        }
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert_eq!(s.st.object(id).face_down.is_none(), accept);
    }
}

#[test]
fn choosing_in_resolution_ignores_ward_and_permits_declining() {
    let mut sc = setup(&[CHOOSE]);
    sc.cards(P, Hand, &["Test Sunbeam", "Test Sunbeam", "Test Veil"]);
    sc.card(P, Library, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Veil").pay().pass_all();
    let id = down(&s)[0];
    for accept in [false, true] {
        s.cast("Test Sunbeam").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseCards);
        assert_eq!(s.options(), [OptionDesc::Card { card: id }]);
        s.respond(Response::Pick(if accept { vec![0] } else { vec![] }));
        assert_eq!(s.st.object(id).face_down.is_none(), accept);
    }
    assert!(chars(&s.st, id).is(CardType::Land));
    assert_eq!(s.name(id), "Forest");
}

#[test]
fn repeated_dread_finishes_before_the_second_look_even_when_short() {
    let twice = LOOK.replace("ManifestDread |", "ManifestDread | Amount$ 2 |");
    let mut sc = setup(&[&twice.replace("Strange Dream", "Echo Dream")]);
    sc.cards(P, Library, &["Island", "Forest", "Test Pale Gull"]);
    sc.card(P, Hand, "Test Echo Dream");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Dream").pay().pass_all();
    s.respond(Response::Pick(vec![1]));
    assert_eq!(down(&s).len(), 2);
    let events: Vec<_> = s
        .events
        .iter()
        .filter_map(|e| match e {
            Event::LookedAt { cards, .. } => Some(cards.len()),
            Event::ManifestedDread { player: P } => Some(0),
            _ => None,
        })
        .collect();
    assert_eq!(events, [2, 0, 1, 0]);
    let mut sc = setup(&[&twice.replace("Strange Dream", "Echo Dream")]);
    sc.card(P, Hand, "Test Echo Dream");
    let mut s = Script::new(sc.build());
    s.cast("Test Echo Dream").pay().pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::ManifestedDread { .. })), 2);
}

#[test]
fn unfamiliar_turn_up_instructions_remain_blocked() {
    for text in [
        EXPOSE.replace("Mode$ TurnFaceUp", "Mode$ TurnFaceDown"),
        EXPOSE.replace("Mode$ TurnFaceUp", "Mode$ TurnFaceUp | Optional$ True"),
        REVEAL.replace("ValidNewFace$ Creature", "ValidNewFace$ Permanent"),
        CHOOSE.replace("faceDown+YouCtrl", "faceDown+OppCtrl"),
        CHOOSE.replace("Optional$ True", "Optional$ Maybe"),
        CHOOSE.replace("ChoiceTitle$ Select one", "ValidTgts$ Creature"),
    ] {
        assert!(!forge_test_blockers(&text).is_empty(), "{text}");
    }
}

#[test]
fn entry_history_uses_the_status_at_entry_even_after_turning_face_up() {
    const OBSERVER: &str = "Name:Test Diary\nManaCost:1\nTypes:Enchantment\n\
        T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Permanent.faceDown+YouCtrl | Execute$ Record | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
        T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | CheckSVar$ Seen | Execute$ Reward | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
        SVar:Record:DB$ GainLife | LifeAmount$ 2\n\
        SVar:Seen:Count$ThisTurnEntered_Battlefield_Creature.faceDown+YouCtrl\n\
        SVar:Reward:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
    let mut sc = setup(&[EXPOSE, OBSERVER]);
    sc.turn(P, Step::PostcombatMain);
    sc.card(P, Battlefield, "Test Diary");
    sc.cards(P, Hand, &["Test Clear Skies", "Test Summon Mist"]);
    sc.card(P, Library, "Forest");
    let mut s = Script::new(sc.build());
    s.cast("Test Summon Mist").pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    let id = down(&s)[0];
    assert_eq!(s.st.player(P).life, 42);
    s.cast("Test Clear Skies")
        .target_object(id)
        .pay()
        .pass_all();
    assert!(chars(&s.st, id).is(CardType::Land));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::End);
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(P).life, 45);
}

// D-1318. A status defined by the effect, independent of manifest or cloak.
const GARDENER: &str = "Name:Test Grove Tender\nManaCost:3 G\nTypes:Creature Druid\nPT:2/4\n\
T:Mode$ ChangesZone | Origin$ Battlefield | Destination$ Graveyard | ValidCard$ Creature.YouCtrl+!token+Other | TriggerZones$ Battlefield | OptionalDecider$ You | Execute$ Plant | TriggerDescription$ Text.\n\
SVar:Plant:DB$ ChangeZone | Defined$ TriggeredNewCardLKICopy | Origin$ Graveyard | Destination$ Battlefield | FaceDown$ True | FaceDownSetType$ Land & Forest\nOracle:Text.";
const KILL: &str = "Name:Test Wilt\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const CLAIM: &str = "Name:Test Borrow Bird\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const EMPTY: &str = "Name:Test Fall Away\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZoneAll | Origin$ Graveyard | Destination$ Exile | ChangeType$ Card | SpellDescription$ Text.\nOracle:Text.";
fn grove(owner: PlayerId) -> Script {
    let mut sc = setup(&[GARDENER, KILL, CLAIM, EMPTY]);
    sc.card(P, Battlefield, "Test Grove Tender");
    let bird = sc.card(owner, Battlefield, "Test Pale Gull");
    sc.cards(P, Battlefield, &["Island"; 2]);
    sc.cards(P, Hand, &["Test Wilt", "Test Fall Away"]);
    if owner == Q {
        sc.card(P, Hand, "Test Borrow Bird");
    }
    let mut s = Script::new(sc.build());
    if owner == Q {
        s.cast("Test Borrow Bird").target_object(bird).pass_all();
    }
    s.cast("Test Wilt").target_object(bird).pass_all();
    assert!(s.find(owner, Graveyard, "Test Pale Gull").is_some());
    assert_eq!(s.st.stack.len(), 1);
    s
}
#[test]
fn a_face_down_forest_is_a_nonbasic_land_and_only_the_printed_turn_up_route_works() {
    let mut s = grove(P);
    s.pass_all().pick("plant", |_, o| *o == OptionDesc::Accept);
    let id = down(&s)[0];
    let c = chars(&s.st, id);
    assert_eq!(c.card_types, [CardType::Land]);
    assert!(c.has_subtype("Forest"));
    assert!(c.colors.is_empty() && c.supertypes.is_empty() && c.mana_cost.is_none());
    assert!(c.name.is_empty() && c.power.is_none() && c.toughness.is_none());
    assert_eq!(s.st.player(P).life, 40);
    assert_eq!(options(&s, id), [TurnUpKind::Megamorph]);
    s.pick("green",|_,o|matches!(o,OptionDesc::TapForMana{source,mana:engine_core::mana::ManaType::Green,..} if *source==id));
    turn(&mut s, id, TurnUpKind::Megamorph);
    let c = chars(&s.st, id);
    assert!(!c.has_subtype("Forest") && !c.is(CardType::Land));
    assert_eq!(c.power, Some(4));
    assert!(s.st.object(id).tapped);
    assert_eq!(s.st.player(P).life, 40);
}
#[test]
fn an_opponents_card_returns_under_its_owners_control_and_hides_its_face() {
    let mut s = grove(Q);
    s.pass_all();
    assert_eq!(s.who(), P);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("plant", |_, o| *o == OptionDesc::Accept);
        let id = down(g)[0];
        assert_eq!(chars(&g.st, id).controller, Q);
        for seat in [Seat::Spectator, Seat::Player(P), Seat::Player(Q)] {
            let v = seat_view(&g.st, seat);
            let view = v.battlefield.iter().find(|x| x.id == id).unwrap();
            assert_eq!(view.face_down, Some(FaceDown::Forest));
            assert_eq!(view.underneath.is_some(), seat == Seat::Player(Q));
        }
    }
    assert_eq!(save_json(&s.st), save_json(&saved.st));
}
#[test]
fn neither_declining_nor_losing_the_graveyard_object_returns_a_forest() {
    for leave in [false, true] {
        let mut s = grove(P);
        if leave {
            s.cast("Test Fall Away").pass_all();
        }
        s.pass_all();
        if s.has(|_, o| *o == OptionDesc::Decline) {
            s.pick("choice", |_, o| {
                *o == if leave {
                    OptionDesc::Accept
                } else {
                    OptionDesc::Decline
                }
            });
        }
        assert!(down(&s).is_empty());
        assert!(
            s.find(P, if leave { Exile } else { Graveyard }, "Test Pale Gull")
                .is_some()
        );
    }
}
#[test]
fn only_the_specified_face_down_characteristics_are_supported() {
    for bad in [
        GARDENER.replace("Land & Forest", "Land & Island"),
        GARDENER.replace("FaceDown$ True", "FaceDown$ False"),
        GARDENER.replace(" | FaceDownSetType$ Land & Forest", ""),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}
