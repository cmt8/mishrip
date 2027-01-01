//! D-136. Invented amass scripts and games. See docs/rules-notes/d136-amass.md.

use card_model::describe::rules_text;
use card_model::{CardType, CounterKind, CreatureType};
use engine_core::client::Seat;
use engine_core::layers::chars;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::view::seat_view;
use engine_core::zones::Zone;
use engine_core::{
    Agent, ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response,
    player_view, step,
};
use harness::script::Script;
use harness::{
    forge_test_blockers, forge_test_blockers_with_tokens, forge_test_catalog, load_json, save_json,
};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const TOKENS: [(&str, &str); 4] = [
    (
        "b_0_0_orc_army",
        "Name:Test Orc Band\nManaCost:no cost\nColors:black\nTypes:Creature Orc Army\nPT:0/0\nOracle:Text.",
    ),
    (
        "b_0_0_zombie_army",
        "Name:Test Skull Band\nManaCost:no cost\nColors:black\nTypes:Creature Zombie Army\nPT:0/0\nOracle:Text.",
    ),
    (
        "b_0_0_goblin_army",
        "Name:Test Cave Band\nManaCost:no cost\nColors:black\nTypes:Creature Goblin Army\nPT:0/0\nOracle:Text.",
    ),
    (
        "c_a_test_cache",
        "Name:Test Cache\nManaCost:no cost\nTypes:Artifact\nOracle:Text.",
    ),
];

fn card(name: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:1\nTypes:{types}\n{body}\nOracle:Text.")
}

fn spell(kind: &str, n: u32) -> String {
    card(
        &format!("Test Call {kind}"),
        "Sorcery",
        &format!("A:SP$ Amass | Type$ {kind} | Num$ {n} | SpellDescription$ Text."),
    )
}

fn scenario(cards: &[&str]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(cards, &TOKENS),
        136,
    );
    for p in [P0, P1] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(P0, Step::PrecombatMain);
    sc.cards(P0, Zone::Battlefield, &["Forest"; 5]);
    sc
}

fn counters(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::PlusOne)
}

fn tokens(s: &Script) -> usize {
    s.count(|e| matches!(e, Event::TokenCreated { .. }))
}

// CR 701.47a, 111.2–3, 704.4. The new token lives long enough to receive
// counters. Another player's Army doesn't stop creation. Repeated amass adds
// counters and the missing creature type without replacing any old ones.
#[test]
fn create_then_reinforce_the_same_army() {
    let enemy = card("Test Rival Host", "Creature Human Army", "PT:4/4");
    let mut sc = scenario(&[&enemy, &spell("Orc", 1), &spell("Zombie", 2)]);
    let rival = sc.card(P1, Zone::Battlefield, "Test Rival Host");
    let id = sc.card(P0, Zone::Hand, "Test Call Orc");
    sc.cards(P0, Zone::Hand, &["Test Call Zombie"; 2]);
    let mut s = Script::new(sc.build());
    assert_eq!(rules_text(s.st.card_def(id)), ["Amass Orcs 1."]);
    s.cast("Test Call Orc").pay().pass_all();
    let army = s.find(P0, Zone::Battlefield, "Test Orc Band").unwrap();
    assert_eq!(counters(&s, army), 1);
    let c = chars(&s.st, army);
    assert!(c.is(CardType::Creature) && c.has_subtype("Orc") && c.has_subtype("Army"));
    assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
    assert_eq!(s.kind(), ChoiceKind::Priority);
    for n in [3, 5] {
        s.cast("Test Call Zombie").pay().pass_all();
        assert_eq!(counters(&s, army), n);
    }
    assert_eq!(tokens(&s), 1);
    assert_eq!(counters(&s, rival), 0);
    assert_eq!(
        s.count(|e| matches!(e, Event::ContinuousEffectBegan { .. })),
        1
    );
    // CR 611.2a,c. It still has the new type after cleanup.
    for _ in 0..50 {
        if s.st.turn.active == P1 {
            break;
        }
        s.pass();
    }
    assert_eq!(s.st.turn.active, P1);
    let c = chars(&s.st, army);
    assert!(c.has_subtype("Orc") && c.has_subtype("Army") && c.has_subtype("Zombie"));
    assert_eq!((c.power, c.toughness), (Some(5), Some(5)));
}

// CR 702.73a, 115.10a. Changeling counts as an Army and already has the
// subtype. Shroud doesn't prevent the nontargeted instruction.
#[test]
fn an_army_by_changeling_needs_no_type_effect() {
    let creature = card(
        "Test Many Masks",
        "Creature Shapeshifter",
        "PT:1/3\nK:Changeling\nK:Shroud",
    );
    let mut sc = scenario(&[&creature, &spell("Goblin", 2)]);
    let id = sc.card(P0, Zone::Battlefield, "Test Many Masks");
    sc.card(P0, Zone::Hand, "Test Call Goblin");
    let mut s = Script::new(sc.build());
    s.cast("Test Call Goblin").pay().pass_all();
    assert_eq!(tokens(&s), 0);
    assert_eq!(counters(&s, id), 2);
    assert_eq!(
        s.count(|e| matches!(e, Event::ContinuousEffectBegan { .. })),
        0
    );
}

fn replacement(with: &str) -> String {
    card(
        "Test Echoes",
        "Enchantment",
        &format!(
            "R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ More | Description$ Text.\n\
         SVar:More:DB$ ReplaceToken | {with}"
        ),
    )
}

// CR 701.47a, 608.2d, 614.6, 704.4. Choose after creation. Both 0/0
// tokens must be available. A separate counter doubler affects only the
// chosen token. The unchosen one dies when state-based actions are checked.
#[test]
fn choose_between_doubled_tokens_before_counters_are_doubled() {
    let echo = replacement("Type$ Amount");
    let mirror = card(
        "Test Second Echo",
        "Enchantment",
        "R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Creature.YouCtrl+inZoneBattlefield | ValidCounterType$ P1P1 | ReplaceWith$ More | Description$ Text.\n\
         SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X\n\
         SVar:X:ReplaceCount$CounterNum/Twice",
    );
    for chosen in [0, 1] {
        let mut sc = scenario(&[&echo, &mirror, &spell("Orc", 2)]);
        sc.cards(P0, Zone::Battlefield, &["Test Echoes", "Test Second Echo"]);
        sc.card(P0, Zone::Hand, "Test Call Orc");
        let mut s = Script::new(sc.build());
        s.cast("Test Call Orc").pay().pass_all();
        assert_eq!(tokens(&s), 2);
        assert_eq!(
            s.kind(),
            ChoiceKind::Amass {
                subtype: CreatureType::named("Orc").unwrap(),
                count: 2
            }
        );
        assert_eq!(s.who(), P0);
        assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
        let armies: Vec<_> = s
            .options()
            .iter()
            .map(|o| {
                let OptionDesc::Card { card } = o else {
                    panic!()
                };
                assert_eq!(chars(&s.st, *card).toughness, Some(0));
                *card
            })
            .collect();
        assert_eq!(armies.len(), 2);
        let view = player_view(&s.st, P0);
        assert_eq!(view.decision.as_ref(), Some(s.decision()));
        let guest = seat_view(&s.st, Seat::Spectator);
        assert_eq!(guest.waiting, Some((P0, s.kind())));
        assert!(guest.decision.is_none());
        let mut agent = ai::HeuristicAgent::new(1, s.st.catalog.clone());
        assert_eq!(agent.decide(&view, s.decision()), Response::Pick(vec![0]));
        let mut random = ai::RandomAgent::new(1);
        s.decision()
            .validate(&random.decide(&view, s.decision()))
            .unwrap();
        let before = s.st.state_hash();
        for bad in [vec![], vec![0, 1], vec![2]] {
            assert!(step(&mut s.st, Response::Pick(bad)).is_err());
            assert_eq!(s.st.state_hash(), before);
        }
        let mut loaded = load_json(&save_json(&s.st)).unwrap();
        let mut cloned = s.st.clone();
        let pick = Response::Pick(vec![chosen]);
        let a = step(&mut loaded, pick.clone()).unwrap();
        let b = step(&mut cloned, pick.clone()).unwrap();
        assert_eq!(a.truth, b.truth);
        assert_eq!(a.next, b.next);
        s.respond(pick);
        assert_eq!(s.st.state_hash(), loaded.state_hash());
        assert_eq!(s.st.state_hash(), cloned.state_hash());
        assert_eq!(counters(&s, armies[chosen]), 4);
        assert!(!s.st.objects.contains_key(&armies[1 - chosen]));
    }
}

// CR 614.6, 701.47a,b. The token was replaced by a noncreature.
// The rest of the ability still resolves and creation isn't retried.
#[test]
fn no_army_after_a_token_replacement() {
    let replace = replacement("Type$ ReplaceToken | TokenScript$ c_a_test_cache");
    let call = card(
        "Test Signal",
        "Sorcery",
        "A:SP$ Amass | Type$ Orc | Num$ 3 | SubAbility$ After | SpellDescription$ Text.\n\
         SVar:After:DB$ GainLife | LifeAmount$ 1",
    );
    let mut sc = scenario(&[&replace, &call]);
    sc.card(P0, Zone::Battlefield, "Test Echoes");
    sc.card(P0, Zone::Hand, "Test Signal");
    let mut s = Script::new(sc.build());
    s.cast("Test Signal").pay().pass_all();
    assert_eq!(s.st.player(P0).life, 21);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Amassed {
                army: None,
                count: 3,
                ..
            }
        )),
        1
    );
    assert_eq!(tokens(&s), 1);
    let cache = s.find(P0, Zone::Battlefield, "Test Cache").unwrap();
    assert_eq!(counters(&s, cache), 0);
    assert!(!chars(&s.st, cache).has_subtype("Orc"));
}

// CR 701.47a, 704.5f. Amass 0 still makes a token where necessary,
// or adds the subtype to an Army already in play.
#[test]
fn zero_counters_still_means_amass() {
    let army = card("Test Row", "Creature Soldier Army", "PT:2/3");
    for already in [true, false] {
        let mut sc = scenario(&[&army, &spell("Orc", 0)]);
        let id = already.then(|| sc.card(P0, Zone::Battlefield, "Test Row"));
        sc.card(P0, Zone::Hand, "Test Call Orc");
        let mut s = Script::new(sc.build());
        s.cast("Test Call Orc").pay().pass_all();
        assert_eq!(s.count(|e| matches!(e, Event::CountersPut { .. })), 0);
        if let Some(id) = id {
            let c = chars(&s.st, id);
            assert!(c.has_subtype("Orc") && c.has_subtype("Soldier"));
            assert_eq!(tokens(&s), 0);
        } else {
            assert_eq!(tokens(&s), 1);
            assert!(s.find(P0, Zone::Battlefield, "Test Orc Band").is_none());
        }
    }
}

// CR 608.2c,h. Count the hand after drawing, with the spell on the stack.
#[test]
fn count_when_the_instruction_is_reached() {
    let draw = card(
        "Test Recruit",
        "Sorcery",
        "A:SP$ Draw | NumCards$ 2 | SubAbility$ Raise | SpellDescription$ Text.\n\
         SVar:Raise:DB$ Amass | Type$ Zombie | Num$ X\n\
         SVar:X:Count$ValidHand Card.YouOwn",
    );
    let mut sc = scenario(&[&draw]);
    sc.cards(P0, Zone::Hand, &["Test Recruit", "Forest"]);
    let mut s = Script::new(sc.build());
    s.cast("Test Recruit").pay().pass_all();
    let id = s.find(P0, Zone::Battlefield, "Test Skull Band").unwrap();
    assert_eq!(counters(&s, id), 3);
}

#[test]
fn unsupported_amass_and_absent_token_are_blockers() {
    for (line, why) in [
        ("Amass | Type$ Orc", "Amass:no Num"),
        ("Amass | Num$ 2", "Amass:missing or unknown creature type"),
        (
            "Amass | Num$ 2 | Type$ MadeUp",
            "Amass:missing or unknown creature type",
        ),
        (
            "Amass | Num$ 2 | Type$ Orc | Defined$ Opponent",
            "Amass:other player",
        ),
        (
            "Amass | Num$ 2 | Type$ Orc | RememberAmass$ True",
            "param:Amass.RememberAmass",
        ),
        (
            "Amass | Num$ 2 | Type$ Orc | ValidTgts$ Creature",
            "param:Amass.ValidTgts",
        ),
        (
            "Amass | Num$ 2 | Type$ Orc | TokenTapped$ True",
            "param:Amass.TokenTapped",
        ),
        ("Amass | Num$ 2 | Type$ Orc", "token:b_0_0_orc_army"),
    ] {
        let blockers = forge_test_blockers(&card(
            "Test Invalid",
            "Instant",
            &format!("A:SP$ {line} | SpellDescription$ Text."),
        ));
        assert!(
            blockers.iter().any(|b| b == why),
            "{line}: expected {why}, got {blockers:?}"
        );
    }
}

// CR 701.47b,c. The chosen creature is the amassed Army even if it got
// no counters. This is a choice among existing creatures, not the tokens
// made by the action. Its identity is public.
#[test]
fn remember_one_existing_army_and_announce_it() {
    let call = card(
        "Test Signal Fire",
        "Sorcery",
        "A:SP$ Amass | Type$ Goblin | Num$ 0 | RememberAmass$ True | SubAbility$ Mill | SpellDescription$ Text.\n\
         SVar:Mill:DB$ Mill | ValidTgts$ Player | NumCards$ X | SubAbility$ Forget\n\
         SVar:X:Remembered$CardPower\n\
         SVar:Forget:DB$ Cleanup | ClearRemembered$ True",
    );
    let weak = card("Test Small Brigade", "Creature Elf Army", "PT:1/1");
    let strong = card("Test Large Brigade", "Creature Knight Army", "PT:4/5");
    let mut sc = scenario(&[&call, &weak, &strong]);
    let a = sc.card(P0, Zone::Battlefield, "Test Small Brigade");
    let b = sc.card(P0, Zone::Battlefield, "Test Large Brigade");
    let id = sc.card(P0, Zone::Hand, "Test Signal Fire");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(words.contains("the amassed Army's power"), "{words}");
    s.cast("Test Signal Fire")
        .target_player(P1)
        .pay()
        .pass_all();
    assert!(matches!(s.kind(), ChoiceKind::Amass { count: 0, .. }));
    let view = seat_view(&s.st, Seat::Spectator);
    let mut reader = engine_core::client::EventView::new(&s.st, Seat::Spectator);
    let mut log = harness::text::Narrator::new(s.st.catalog.clone(), &view);
    let start = s.events.len();
    s.pick(
        "larger army",
        |_, o| matches!(o,OptionDesc::Card { card } if *card == b),
    );
    let events = reader.redact(&s.events[start..]);
    assert!(
        events.iter().any(
            |e| matches!(e,Event::Amassed { player: P0, army:Some(o), count:0, .. } if *o == b)
        )
    );
    let text = log.lines(&events).join(" ");
    assert!(
        text.contains("amasses Goblins 0") && text.contains("Test Large Brigade"),
        "{text}"
    );
    assert!(chars(&s.st, b).has_subtype("Goblin"));
    assert!(!chars(&s.st, a).has_subtype("Goblin"));
    assert_eq!(tokens(&s), 0);
    assert_eq!(s.st.zones.list(Zone::Graveyard, P1).len(), 4);
}

// CR 701.47c. A token replacement can make an unrelated token. Only the
// creature chosen for amass should be used by a subsequent instruction.
#[test]
fn remember_the_army_and_no_other_token() {
    let echo = replacement("Type$ AddToken | TokenScript$ c_a_test_cache | Amount$ 1");
    let call = card(
        "Test Roll Call",
        "Sorcery",
        "A:SP$ Amass | Type$ Zombie | Num$ 1 | RememberAmass$ True | SubAbility$ Tap | SpellDescription$ Text.\n\
         SVar:Tap:DB$ Tap | Defined$ Remembered | SubAbility$ Forget\n\
         SVar:Forget:DB$ Cleanup | ClearRemembered$ True",
    );
    let mut sc = scenario(&[&echo, &call]);
    sc.card(P0, Zone::Battlefield, "Test Echoes");
    sc.card(P0, Zone::Hand, "Test Roll Call");
    let mut s = Script::new(sc.build());
    s.cast("Test Roll Call").pay().pass_all();
    let army = s.find(P0, Zone::Battlefield, "Test Skull Band").unwrap();
    let cache = s.find(P0, Zone::Battlefield, "Test Cache").unwrap();
    assert!(s.st.object(army).tapped);
    assert!(!s.st.object(cache).tapped);
}

// D-2491. CR 120.3, 701.47c. Damage is by the chosen Army, including
// damage traits, with the power it has after the full amass process.
fn rally() -> String {
    card(
        "Test Rally",
        "Sorcery",
        "A:SP$ Amass | Type$ Zombie | Num$ 2 | RememberAmass$ True | SubAbility$ Strike | SpellDescription$ Text.\n\
        SVar:Strike:DB$ DamageAll | DamageSource$ Remembered | NumDmg$ P | ValidCards$ Creature.nonArmy | ConditionDefined$ Remembered | ConditionPresent$ Creature | ConditionCompare$ EQ1 | SubAbility$ End\n\
        SVar:P:Remembered$CardPower\nSVar:End:DB$ Cleanup | ClearRemembered$ True",
    )
}
#[test]
fn only_the_chosen_army_deals_damage_to_non_armies() {
    let small = card(
        "Test Small Force",
        "Creature Army",
        "PT:1/1\nK:Lifelink\nK:Deathtouch",
    );
    let large = card("Test Mighty Force", "Creature Army", "PT:5/5");
    let other = card("Test Wood Scout", "Creature Elf", "PT:1/7");
    let mimic = card(
        "Test Painted Scout",
        "Creature Shapeshifter",
        "PT:2/2\nK:Changeling",
    );
    let mut sc = scenario(&[&rally(), &small, &large, &other, &mimic]);
    let a = sc.card(P0, Zone::Battlefield, "Test Small Force");
    let b = sc.card(P0, Zone::Battlefield, "Test Mighty Force");
    let c = sc.card(P1, Zone::Battlefield, "Test Painted Scout");
    for p in [P0, P1] {
        sc.card(p, Zone::Battlefield, "Test Wood Scout");
    }
    let spell = sc.card(P0, Zone::Hand, "Test Rally");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        words.contains("amassed Army deals damage equal to its power to each non-Army creature"),
        "{words}"
    );
    s.cast("Test Rally").pay().pass_all();
    assert!(matches!(s.kind(), ChoiceKind::Amass { count: 2, .. }));
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick("smaller", |_, o| *o == OptionDesc::Card { card: a });
        assert_eq!(
            g.count(
                |e| matches!(e,Event::DamageDealt{source,amount:3,combat:false,..} if *source==a)
            ),
            2
        );
        assert_eq!(g.st.player(P0).life, 26);
        for p in [P0, P1] {
            assert!(g.find(p, Zone::Graveyard, "Test Wood Scout").is_some());
        }
        for o in [a, b, c] {
            assert_eq!(g.st.object(o).zone, Zone::Battlefield);
        }
        assert_eq!(counters(g, a), 2);
        assert_eq!(counters(g, b), 0);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn damage_after_token_replacement_or_with_zero_power() {
    let replace = replacement("Type$ ReplaceToken | TokenScript$ c_a_test_cache");
    let other = card("Test Wood Scout", "Creature Elf", "PT:1/2");
    for (redirect, n) in [(false, 2), (true, 2), (false, 0)] {
        let call = rally().replace("Num$ 2", &format!("Num$ {n}"));
        let mut sc = scenario(&[&call, &replace, &other]);
        if redirect {
            sc.card(P0, Zone::Battlefield, "Test Echoes");
        }
        sc.card(P1, Zone::Battlefield, "Test Wood Scout");
        sc.card(P0, Zone::Hand, "Test Rally");
        let mut s = Script::new(sc.build());
        s.cast("Test Rally").pay().pass_all();
        let hit = !redirect && n > 0;
        assert_eq!(
            s.count(|e| matches!(e, Event::DamageDealt { .. })),
            usize::from(hit)
        );
        assert_eq!(
            s.find(P1, Zone::Graveyard, "Test Wood Scout").is_some(),
            hit
        );
    }
}
#[test]
fn other_remembered_sources_and_amounts_are_not_assumed() {
    assert!(forge_test_blockers_with_tokens(&rally(), &TOKENS).is_empty());
    for bad in [
        rally().replace("RememberAmass$ True | ", ""),
        rally().replace("CardPower", "CardToughness"),
        rally().replace("Creature.nonArmy", "Creature"),
        rally().replace("ConditionCompare$ EQ1", "ConditionCompare$ EQ0"),
        rally().replace("NumDmg$ P", "NumDmg$ P | ValidPlayers$ Opponent"),
    ] {
        assert!(
            !forge_test_blockers_with_tokens(&bad, &TOKENS).is_empty(),
            "{bad}"
        );
    }
}
