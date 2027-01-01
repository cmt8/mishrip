//! D-197. CR 701.57a–c (2026-11-06), invented Forge scripts.
//! See docs/rules-notes/d197-discover.md.
use engine_core::client::{EventView, Seat};
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P: PlayerId = PlayerId(0);
const Q: PlayerId = PlayerId(1);

const WAY: &str = "Name:Test Mesa Road\nManaCost:0\nTypes:Instant\n\
    A:SP$ Discover | Num$ 3 | SpellDescription$ Text.\nOracle:Discover 3.";
const GIFT: &str = "Name:Test Mesa Gift\nManaCost:2 W\nTypes:Sorcery\n\
    A:SP$ GainLife | LifeAmount$ 4 | SpellDescription$ Text.\nOracle:Text.";
const HUGE: &str = "Name:Test Mesa Giant\nManaCost:4\nTypes:Creature Giant\nPT:4/4\nOracle:";
const REPEAT: &str = "Name:Test Mesa Chart\nManaCost:1\nTypes:Artifact\n\
    T:Mode$ Discover | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Again | ActivationLimit$ 1 | TriggerDescription$ Text.\n\
    SVar:Again:DB$ Discover | Num$ X\nSVar:X:TriggerCount$Amount\nOracle:Text.";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![WAY, GIFT, HUGE];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        197,
    );
    sc.turn(P, Step::PrecombatMain);
    sc.library(Q, "Forest", 12);
    sc
}

fn cast(s: &mut Script) {
    s.cast("Test Mesa Road").pay().pass_all();
}
fn offer(s: &Script) -> ObjectId {
    assert!(
        matches!(s.kind(), ChoiceKind::PlayNow { free: true, .. }),
        "{:?}",
        s.kind()
    );
    let [OptionDesc::Card { card }] = s.options() else {
        panic!("{:?}", s.options())
    };
    *card
}
fn names(s: &Script, ids: &[ObjectId]) -> Vec<String> {
    ids.iter().map(|&id| s.name(id)).collect()
}

#[test]
fn cr_701_57a_match_at_the_limit_cast_or_take_into_hand_and_replay() {
    for take in [false, true] {
        let mut sc = scene(&[]);
        sc.card(P, Zone::Hand, "Test Mesa Road");
        let bottom = sc.card(P, Zone::Library, "Island");
        sc.cards(
            P,
            Zone::Library,
            &["Test Mesa Gift", "Mountain", "Test Mesa Giant", "Forest"],
        );
        let st = sc.build();
        let mut view = EventView::new(&st, Seat::Spectator);
        let mut s = Script::new(st);
        cast(&mut s);
        let card = offer(&s);
        assert_eq!(s.name(card), "Test Mesa Gift");
        assert_eq!(s.st.zones.libraries[0], [bottom]);
        assert_eq!(
            names(&s, &s.st.zones.exile),
            ["Forest", "Test Mesa Giant", "Mountain", "Test Mesa Gift"]
        );
        assert!(
            !s.events
                .iter()
                .any(|e| matches!(e, Event::Discovered { .. }))
        );
        let mut resumed = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        for game in [&mut s, &mut resumed] {
            let mut random = names(game, &game.st.zones.exile[..3]);
            let mut rng = game.st.rng.clone();
            random.reverse();
            rng.shuffle(&mut random);
            random.reverse();
            random.push("Island".into());
            game.respond(Response::Pick(if take { vec![] } else { vec![0] }));
            assert_eq!(
                game.count(|e| matches!(
                    e,
                    Event::Discovered {
                        player: P,
                        amount: 3
                    }
                )),
                1
            );
            assert_eq!(game.count(|e| matches!(e, Event::Drew { .. })), 0);
            assert!(game.st.zones.exile.is_empty());
            assert_eq!(names(game, &game.st.zones.libraries[0]), random);
            assert_eq!(game.st.zones.libraries[0].last(), Some(&bottom));
            assert_eq!(game.find(P, Zone::Hand, "Test Mesa Gift").is_some(), take);
            assert_eq!(game.st.stack.len(), usize::from(!take));
            if !take {
                let spell = game
                    .events
                    .iter()
                    .position(|e| matches!(e, Event::CastWhileResolving { free: true, .. }))
                    .unwrap();
                let discover = game
                    .events
                    .iter()
                    .position(|e| matches!(e, Event::Discovered { .. }))
                    .unwrap();
                assert!(spell < discover);
                game.pass_all();
                assert_eq!(game.st.player(P).life, 44);
            }
        }
        let public = view.redact(&s.events);
        assert!(public.contains(&Event::Discovered {
            player: P,
            amount: 3
        }));
        assert_eq!(s.st.state_hash(), resumed.st.state_hash());
    }
}

#[test]
fn cr_701_57a_an_unpayable_or_untargetable_match_stops_the_search() {
    let price = "Name:Test Mesa Toll\nManaCost:1\nTypes:Instant\nA:SP$ GainLife | Cost$ 1 Sac<1/Creature> | LifeAmount$ 7 | SpellDescription$ Text.\nOracle:Text.";
    let bite = "Name:Test Mesa Bite\nManaCost:2\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
    for hit in ["Test Mesa Toll", "Test Mesa Bite"] {
        let mut sc = scene(&[price, bite]);
        sc.card(P, Zone::Hand, "Test Mesa Road");
        sc.cards(P, Zone::Library, &["Test Mesa Gift", hit, "Mountain"]);
        let mut s = Script::new(sc.build());
        cast(&mut s);
        assert_eq!(s.kind(), ChoiceKind::Priority);
        assert!(s.st.stack.is_empty());
        assert!(s.find(P, Zone::Hand, hit).is_some());
        assert_eq!(
            names(&s, &s.st.zones.libraries[0]),
            ["Mountain", "Test Mesa Gift"]
        );
        assert_eq!(s.count(|e| matches!(e, Event::Discovered { .. })), 1);
    }
}

#[test]
fn cr_701_57b_a_discovery_triggers_even_with_an_empty_library_or_no_hit() {
    for top in [
        None,
        Some("Forest"),
        Some("Test Mesa Giant"),
        Some("Test Mesa Gift"),
    ] {
        let mut sc = scene(&[REPEAT]);
        sc.card(P, Zone::Hand, "Test Mesa Road");
        let chart = sc.card(P, Zone::Battlefield, "Test Mesa Chart");
        sc.card(Q, Zone::Battlefield, "Test Mesa Chart");
        if let Some(top) = top {
            sc.card(P, Zone::Library, top);
        }
        let mut s = Script::new(sc.build());
        let text = card_model::describe::rules_text(s.st.card_def(chart)).join(" ");
        assert!(text.contains("Whenever you discover"), "{text}");
        cast(&mut s);
        if top == Some("Test Mesa Gift") {
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].facts.amount, 3);
        s.pass_all();
        assert!(s.st.stack.is_empty());
        assert!(s.st.zones.exile.is_empty());
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::Discovered {
                    player: P,
                    amount: 3
                }
            )),
            2
        );
        assert_eq!(
            s.st.zones.libraries[0].len(),
            usize::from(matches!(top, Some("Forest" | "Test Mesa Giant")))
        );
    }
}

#[test]
fn cr_601_3e_an_alternative_spell_face_must_itself_be_within_the_limit() {
    for cost in [3, 4] {
        let card = format!(
            "Name:Test Mesa Rider\nManaCost:3\nTypes:Creature Human Knight\nPT:3/3\nAlternateMode:Adventure\nOracle:\n\nALTERNATE\n\n\
            Name:Test Mesa Gate\nManaCost:{cost}\nTypes:Sorcery Adventure\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text."
        );
        let mut sc = scene(&[&card]);
        sc.card(P, Zone::Hand, "Test Mesa Road");
        sc.card(P, Zone::Library, "Test Mesa Rider");
        let mut s = Script::new(sc.build());
        cast(&mut s);
        if cost == 3 {
            assert_eq!(s.options().len(), 2);
            s.cast_face("Test Mesa Gate").pass_all();
            assert_eq!(s.st.player(P).life, 43);
            assert!(s.find(P, Zone::Exile, "Test Mesa Rider").is_some());
        } else {
            assert_eq!(s.name(offer(&s)), "Test Mesa Rider");
            s.respond(Response::Pick(vec![]));
            assert!(s.find(P, Zone::Hand, "Test Mesa Rider").is_some());
        }
    }
}

#[test]
fn cr_701_57a_zero_can_match_and_a_free_cast_uses_x_zero() {
    let zero = "Name:Test Mesa Stone\nManaCost:0\nTypes:Artifact\nA:AB$ Discover | Cost$ T Sac<1/CARDNAME> | Num$ 0 | SorcerySpeed$ True | SpellDescription$ Text.\nOracle:Text.";
    let free = "Name:Test Mesa Spray\nManaCost:X\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ X | SpellDescription$ Text.\nSVar:X:Count$xPaid\nOracle:Text.";
    let mut sc = scene(&[zero, free]);
    sc.card(P, Zone::Battlefield, "Test Mesa Stone");
    sc.cards(
        P,
        Zone::Library,
        &["Test Mesa Spray", "Test Mesa Gift", "Forest"],
    );
    let mut s = Script::new(sc.build());
    s.activate("Test Mesa Stone").pay().pass_all();
    assert_eq!(s.name(offer(&s)), "Test Mesa Spray");
    s.respond(Response::Pick(vec![0]));
    assert_eq!(s.st.stack[0].x, 0);
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::Discovered {
                player: P,
                amount: 0
            }
        )),
        1
    );
    s.pass_all();
    assert_eq!(s.st.player(P).life, 40);
}

#[test]
fn cr_701_57_discoveries_follow_other_instructions_and_keep_separate_exile_lists() {
    let road = WAY
        .replace("Test Mesa Road", "Test Mesa Fork")
        .replace("Num$ 3", "Num$ 3 | SubAbility$ More")
        .replace("Oracle:", "SVar:More:DB$ Discover | Num$ 2\nOracle:");
    let mut sc = scene(&[&road]);
    sc.card(P, Zone::Hand, "Test Mesa Fork");
    sc.cards(
        P,
        Zone::Library,
        &["Test Mesa Road", "Test Mesa Gift", "Forest"],
    );
    let mut s = Script::new(sc.build());
    s.cast("Test Mesa Fork").pay().pass_all();
    assert_eq!(s.name(offer(&s)), "Test Mesa Gift");
    s.respond(Response::Pick(vec![]));
    assert_eq!(s.name(offer(&s)), "Test Mesa Road");
    s.respond(Response::Pick(vec![]));
    assert!(s.find(P, Zone::Hand, "Test Mesa Road").is_some());
    assert!(s.find(P, Zone::Hand, "Test Mesa Gift").is_some());
    assert_eq!(names(&s, &s.st.zones.libraries[0]), ["Forest"]);
    assert_eq!(s.count(|e| matches!(e, Event::Discovered { .. })), 2);
}

#[test]
fn unsupported_recipients_memory_and_trigger_conditions_stay_blocked() {
    for bad in [
        WAY.replace("Num$ 3", "Num$ 3 | Defined$ TargetedOwner"),
        WAY.replace("Num$ 3", "Num$ 3 | ValidTgts$ Player"),
        WAY.replace("Num$ 3", "Num$ 3 | RememberDiscovered$ True"),
        WAY.replace("Num$ 3", "Num$ Mystery"),
        WAY.replace(" | Num$ 3", ""),
        REPEAT.replace("ActivationLimit$ 1", "ResolvedLimit$ 1"),
        REPEAT.replace("ValidPlayer$ You", "ValidPlayer$ ChosenPlayer"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}

// D-629. The reward depends on the card in exile, even if the spell
// subsequently has a different mana value or never reaches the stack.
const DIG:&str="Name:Test Mesa Strike
ManaCost:0
Types:Sorcery
A:SP$ Discover | Num$ 3 | RememberDiscovered$ True | SubAbility$ Make | SpellDescription$ Text.
SVar:Make:DB$ Token | TokenScript$ c_a_test_cache | TokenTapped$ True | TokenAmount$ Remembered$CardManaCost/NMinus.3 | ConditionDefined$ Remembered | ConditionPresent$ Card.cmcLT3 | SubAbility$ Clear
SVar:Clear:DB$ Cleanup | ClearRemembered$ True
Oracle:Text.";
const RIDER: &str = "Name:Test Mesa Runner\nManaCost:1\nTypes:Creature Human Knight\nPT:1/1\nAlternateMode:Adventure\nOracle:\n\nALTERNATE\n\nName:Test Mesa Run\nManaCost:3\nTypes:Sorcery Adventure\nA:SP$ GainLife | LifeAmount$ 3 | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Mesa Echo\nManaCost:1\nTypes:Enchantment\nR:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ More | Description$ Text.\nSVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";

fn strike(lib: &[&str], double: bool) -> Script {
    let token = "Name:Test Cache\nManaCost:no cost\nTypes:Artifact\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[DIG, RIDER, GIFT, HUGE, ECHO, REPEAT],
            &[("c_a_test_cache", token)],
        ),
        629,
    );
    sc.turn(P, Step::PrecombatMain);
    sc.library(Q, "Forest", 12);
    sc.card(P, Zone::Hand, "Test Mesa Strike");
    if double {
        sc.card(P, Zone::Battlefield, "Test Mesa Echo");
    }
    sc.cards(P, Zone::Library, lib);
    let mut s = Script::new(sc.build());
    s.cast("Test Mesa Strike").pay().pass_all();
    s
}
fn rewards(s: &Script, expected: usize) {
    let done = s
        .events
        .iter()
        .position(|e| {
            matches!(
                e,
                Event::Discovered {
                    player: P,
                    amount: 3
                }
            )
        })
        .unwrap();
    assert_eq!(
        s.count(|e| matches!(e, Event::TokenCreated { .. })),
        expected
    );
    for (i, e) in s.events.iter().enumerate() {
        if let Event::TokenCreated {
            object, controller, ..
        } = e
        {
            assert!(i > done);
            assert_eq!(*controller, P);
            assert_eq!(s.name(*object), "Test Cache");
            assert!(s.st.object(*object).tapped);
        }
    }
}
#[test]
fn tapped_reward_after_discovery_uses_the_exiled_card_even_for_an_adventure() {
    for double in [false, true] {
        let mut s = strike(&["Test Mesa Runner", "Test Mesa Giant", "Island"], double);
        assert_eq!(s.options().len(), 2);
        assert_eq!(s.count(|e| matches!(e, Event::TokenCreated { .. })), 0);
        let mut take = Script::new(harness::load_json(&harness::save_json(&s.st)).unwrap());
        take.respond(Response::Pick(vec![]));
        assert!(take.find(P, Zone::Hand, "Test Mesa Runner").is_some());
        s.cast_face("Test Mesa Run");
        assert_eq!(s.st.stack.len(), 1);
        for game in [&s, &take] {
            rewards(game, if double { 4 } else { 2 });
        }
        s.pass_all();
        assert_eq!(s.st.player(P).life, 43);
    }
}
#[test]
fn discovery_reward_requires_a_last_card_below_the_limit() {
    let mut exact = strike(&["Test Mesa Gift"], false);
    exact.respond(Response::Pick(vec![]));
    rewards(&exact, 0);
    rewards(&strike(&[], false), 0);
    rewards(&strike(&["Test Mesa Giant", "Plains"], false), 0);
    // CR 701.57c tests the final card exiled, even a last land.
    rewards(&strike(&["Plains", "Test Mesa Giant"], false), 3);
}
#[test]
fn require_a_matching_discovery_bound_tapped_reward_and_cleanup() {
    for bad in [
        DIG.replace("cmcLT3", "cmcLE3"),
        DIG.replace("NMinus.3", "NMinus.2"),
        DIG.replace("TokenTapped$ True", "TokenTapped$ False"),
        DIG.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        DIG.replace("Num$ 3", "Num$ X"),
        DIG.replace("ConditionDefined$ Remembered", "ConditionDefined$ You"),
        DIG.replace("DB$ Token", "DB$ Token | TokenOwner$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "compiled {bad}");
    }
}
