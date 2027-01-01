//! D-874. Face-down results, private choices, and spending permissions.
mod knowledge;
use card_model::{CardDefId, FaceDown};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive,
    client::{EventView, Seat},
    mana::ManaType::{Colorless, Green},
    player_view, seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const LOOK: &str = "Name:Test Lagoon Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/2\n\
 T:Mode$ ChangesZone | ValidCard$ Card.Self | Origin$ Any | Destination$ Battlefield | Execute$ Peek\n\
 SVar:Peek:DB$ Dig | ValidTgts$ Opponent | DigNum$ 4 | ChangeNum$ 1 | ChangeValid$ Card | DestinationZone$ Exile | DestinationZone2$ Library | RestRandomOrder$ True | ExileFaceDown$ True | WithMayLook$ True | RememberChanged$ True | SubAbility$ Allow\n";
const PAIR: &str = "Name:Test Shelf Pair\nManaCost:0\nTypes:Instant\n\
 A:SP$ Dig | ValidTgts$ Opponent | DigNum$ 2 | ChangeNum$ 1 | ChangeValid$ Card | DestinationZone$ Exile | DestinationZone2$ Library | ExileFaceDown$ True | WithMayLook$ True | RememberChanged$ True | SubAbility$ Allow\n";
const BULK: &str = "Name:Test Open Vault\nManaCost:X\nTypes:Instant\n\
 A:SP$ Dig | ValidTgts$ Opponent | DigNum$ X | ChangeNum$ All | DestinationZone$ Exile | ExileFaceDown$ True | WithMayLook$ True | RememberChanged$ True | SubAbility$ Allow\n\
 SVar:X:Count$xPaid\n";
const RULE: &str = "SVar:Allow:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Borrow | Duration$ Permanent | ForgetOnMoved$ Exile | SubAbility$ Clear\n\
 SVar:Borrow:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | MayPlayIgnoreType$ True\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\nOracle:Text.";
const FEE: &str = "Name:Test Sharp Pebble\nManaCost:U C\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 4\nOracle:Text.";
const ROCK: &str = "Name:Test Grey Fen\nManaCost:no cost\nTypes:Land\nA:AB$ Mana | Cost$ T | Produced$ C\nOracle:Text.";
const RESTRICT: &str = "Name:Test Quarry Chip\nManaCost:1\nTypes:Artifact\nA:AB$ Mana | Cost$ T | Produced$ G | RestrictValid$ Spell.Creature\nOracle:Text.";
const MODAL: &str = "Name:Test Grey Tern\nManaCost:0\nTypes:Creature Bird\nPT:2/1\nAlternateMode:Modal\nOracle:\n\nALTERNATE\n\nName:Test Gravel Creek\nManaCost:no cost\nTypes:Land\nOracle:";

fn scene(spell: &str) -> Scenario {
    let rule = match spell {
        LOOK => RULE.replace("Card.IsRemembered", "Card.IsRemembered+nonLand"),
        PAIR => RULE.replace("MayPlayIgnoreType", "Secondary$ True | MayPlayIgnoreColor"),
        _ => RULE.to_owned(),
    };
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(
            &[&format!("{spell}{rule}"), FEE, ROCK, RESTRICT, MODAL],
            &[],
        ),
        874,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(A, "Forest", 6);
    sc.card(
        A,
        Hand,
        spell.lines().next().unwrap().strip_prefix("Name:").unwrap(),
    );
    sc
}
fn peek(s: &mut Script) {
    s.cast("Test Lagoon Owl")
        .pass_all()
        .target_player(B)
        .pass_all();
}
fn pick(s: &mut Script, id: ObjectId) -> ObjectId {
    assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
    s.pick("one", |_, o| *o == OptionDesc::Card { card: id });
    assert_eq!(s.kind(), ChoiceKind::Priority);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::SearchedLibraryOf { .. } | Event::Shuffled { .. } | Event::Revealed { .. }
        )),
        0
    );
    let result = s.st.zones.exile[0];
    assert_eq!(s.st.object(result).face_down, Some(FaceDown::Exiled));
    assert!(player_view(&s.st, A).exile[0].underneath.is_some());
    result
}
#[test]
fn cr_401_4_only_the_chooser_knows_the_options_and_the_card_taken() {
    let mut sc = scene(LOOK);
    let bottom = sc.card(B, Library, "Test Grey Fen");
    let top = sc.cards(
        B,
        Library,
        &["Test Grey Tern", "Test Sharp Pebble", "Island", "Mountain"],
    );
    let start = sc.build();
    let mut s = Script::new(start.clone());
    peek(&mut s);
    assert_eq!(player_view(&s.st, A).revealed.len(), 4);
    assert!(player_view(&s.st, B).revealed.is_empty());
    assert_eq!(s.options().len(), 4);
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    let mut redacted = None;
    for id in top.iter().copied() {
        let mut branch = Script::new(start.clone());
        peek(&mut branch);
        pick(&mut branch, id);
        let library = &branch.st.zones.libraries[B.index()];
        assert_eq!(library.len(), 4);
        assert_eq!(library[3], bottom);
        let mut reports = Vec::new();
        for seat in [Seat::Player(B), Seat::Spectator] {
            let mut redactor = EventView::new(&start, seat);
            let mut model = knowledge::Model::new(&start, seat);
            let mut events = Vec::new();
            for event in &branch.events {
                let sent = redactor.redact(std::slice::from_ref(event));
                model.check(event, &sent);
                events.extend(sent);
            }
            let view = seat_view(&branch.st, seat);
            model.check_view(&branch.st, &view);
            assert_eq!(view.exile[0].card, CardDefId::FORETOLD);
            assert_eq!(view.exile[0].underneath, None);
            reports.push((view, events));
        }
        if let Some(last) = redacted {
            assert_eq!(last, reports);
        }
        redacted = Some(reports);
    }
    pick(&mut s, top[0]);
    pick(&mut replay, top[0]);
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}

#[test]
fn cr_609_4b_any_type_and_any_color_are_distinct_and_keep_mana_restrictions() {
    for spell in [LOOK, PAIR] {
        for land in ["Forest", "Test Grey Fen", "Test Quarry Chip"] {
            let mut sc = scene(spell);
            sc.cards(A, Battlefield, &["Forest", land]);
            let normal = sc.card(A, Hand, "Test Sharp Pebble");
            let rest = sc.card(B, Library, "Test Grey Tern");
            let id = sc.card(B, Library, "Test Sharp Pebble");
            let mut s = Script::new(sc.build());
            if spell == LOOK {
                peek(&mut s);
            } else {
                s.cast("Test Shelf Pair").target_player(B).pass_all();
            }
            let found = pick(&mut s, id);
            assert_eq!(s.st.zones.libraries[B.index()], vec![rest]);
            assert!(!s.has(|_, o| *o == OptionDesc::CastSpell { card: normal }));
            let payable = land == "Test Grey Fen" || (spell == LOOK && land == "Forest");
            assert_eq!(
                s.has(|_, o| *o == OptionDesc::CastSpell { card: found }),
                payable
            );
            if payable {
                s.pick("cast the hidden result", |_, o| {
                    *o == OptionDesc::CastSpell { card: found }
                })
                .pay()
                .pass_all();
                assert_eq!(s.st.player(A).life, 24);
                assert!(s.events.iter().any(|e|matches!(e,Event::ManaPaid{player:A,mana,..} if mana.len()==2 && mana.contains(&Green) && mana.contains(&Colorless)==(land=="Test Grey Fen"))));
                assert!(s.find(B, Graveyard, "Test Sharp Pebble").is_some());
            }
        }
    }
}

#[test]
fn cr_305_2_cast_only_excludes_the_back_land_even_when_the_front_is_a_spell() {
    for spell in [LOOK, PAIR] {
        let mut sc = scene(spell);
        sc.card(B, Library, "Test Grey Tern");
        let mut s = Script::new(sc.build());
        if spell == LOOK {
            peek(&mut s);
        } else {
            s.cast("Test Shelf Pair").target_player(B).pass_all();
        }
        let found = s.st.zones.exile[0];
        assert!(s.has(|_, o| *o == OptionDesc::CastSpell { card: found }));
        assert_eq!(
            s.has(|_, o| *o
                == OptionDesc::PlayLandFace {
                    card: found,
                    face: 1
                }),
            spell == PAIR
        );
    }
}

#[test]
fn cr_609_3_direct_exile_uses_available_cards_only_and_each_permission_is_independent() {
    for n in [0, 2, 3] {
        let mut sc = scene(BULK);
        sc.cards(A, Battlefield, &["Forest"; 3]);
        sc.cards(B, Library, &["Test Grey Tern", "Mountain"]);
        let mut s = Script::new(sc.build());
        s.cast("Test Open Vault")
            .x(n)
            .target_player(B)
            .pay()
            .pass_all();
        assert_eq!(
            s.count(|e| matches!(e, Event::LookedAtLibrary { .. } | Event::Shuffled { .. })),
            0
        );
        if n == 0 {
            assert!(s.st.zones.exile.is_empty());
            continue;
        }
        assert_eq!(s.st.zones.exile.len(), 2);
        assert!(
            player_view(&s.st, B)
                .exile
                .iter()
                .all(|o| o.underneath.is_none())
        );
        assert!(
            player_view(&s.st, A)
                .exile
                .iter()
                .all(|o| o.underneath.is_some())
        );
        s.pick("borrowed land", |_, o| {
            matches!(o, OptionDesc::PlayLand { .. })
        });
        assert_eq!(s.st.zones.exile.len(), 1);
        let other = s.st.zones.exile[0];
        s.pick("remaining spell", |_, o| {
            *o == OptionDesc::CastSpell { card: other }
        })
        .pass_all();
        assert!(s.st.zones.exile.is_empty());
        assert!(s.find(B, Battlefield, "Test Grey Tern").is_some());
    }
}

#[test]
fn reject_unknown_order_visibility_and_payment_variants() {
    for bad in [
        LOOK.replace("RestRandomOrder$ True", "RestRandomOrder$ False") + RULE,
        LOOK.replace("ChangeValid$ Card", "ChangeValid$ Creature") + RULE,
        PAIR.replace(
            "DestinationZone2$ Library",
            "DestinationZone2$ Library | LibraryPosition2$ 0",
        ) + RULE,
        PAIR.replace("WithMayLook$ True", "WithMayLook$ False") + RULE,
        BULK.replace("Count$xPaid", "Count$YourLife") + RULE,
        BULK.replace("Opponent", "Player") + RULE,
        format!(
            "{PAIR}{}",
            RULE.replace(
                "MayPlayIgnoreType$ True",
                "MayPlayIgnoreType$ True | MayPlayIgnoreColor$ True"
            )
        ),
        format!(
            "{PAIR}{}",
            RULE.replace("MayPlayIgnoreType$ True", "MayPlayIgnoreType$ False")
        ),
        format!(
            "{PAIR}{}",
            RULE.replace("Card.IsRemembered", "Card.IsRemembered+Creature")
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn cr_716_3d_a_resolving_adventure_has_its_own_distinct_face_up_permission() {
    let route = "Name:Test Vault Hound\nManaCost:0\nTypes:Creature Dog\nPT:2/1\nAlternateMode:Adventure\nOracle:\n\nALTERNATE\n\n\
        Name:Test Quick Rummage\nManaCost:0\nTypes:Instant Adventure\n\
        A:SP$ Dig | ValidTgts$ Opponent | DigNum$ 2 | ChangeNum$ All | DestinationZone$ Exile | ExileFaceDown$ True | WithMayLook$ True | RememberChanged$ True | SubAbility$ Allow\n";
    let rule = RULE.replace(" | MayPlayIgnoreType$ True", "");
    let catalog = forge_test_catalog(&[&format!("{route}{rule}"), FEE], &[]);
    let mut sc = Scenario::new(GameConfig::constructed_1v1(), catalog, 874);
    sc.turn(A, Step::PrecombatMain);
    sc.card(A, Hand, "Test Vault Hound");
    sc.cards(A, Battlefield, &["Forest"; 2]);
    sc.cards(B, Library, &["Test Sharp Pebble", "Mountain"]);
    let mut s = Script::new(sc.build());
    s.cast_face("Test Quick Rummage")
        .target_player(B)
        .pass_all();
    assert_eq!(s.st.zones.exile.len(), 3);
    assert_eq!(
        player_view(&s.st, A)
            .exile
            .iter()
            .filter(|o| o.underneath.is_some())
            .count(),
        2
    );
    assert_eq!(
        s.options()
            .iter()
            .filter(|o| matches!(o, OptionDesc::CastSpell { .. }))
            .count(),
        1
    );
    s.cast("Test Vault Hound").pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    assert!(
        s.st.zones
            .exile
            .iter()
            .all(|id| s.st.object(*id).face_down.is_some())
    );
}
