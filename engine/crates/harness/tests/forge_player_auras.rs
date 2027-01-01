//! D-702. See docs/rules-notes/d702-player-auras.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, player_view, stack::Target,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const BOOK: &str = "Test Ink Seal";
const BELL: &str = "Test Bell Seal";
const INK: &str = "Name:Test Ink Seal\nManaCost:0\nTypes:Enchantment Aura Curse\nK:Enchant:Player\n\
T:Mode$ AttackersDeclared | AttackedTarget$ Player.EnchantedBy | TriggerZones$ Battlefield | Execute$ First | TriggerDescription$ Text.\n\
SVar:First:DB$ Draw | Defined$ You | SubAbility$ Next\n\
SVar:Next:DB$ Draw | Defined$ Player.Opponent+controlsCreature.attacking Player.EnchantedBy\nOracle:Text.";
const CALL: &str = "Name:Test Bell Seal\nManaCost:0\nTypes:Enchantment Aura Curse\nK:Enchant:Player\n\
T:Mode$ AttackersDeclared | AttackedTarget$ Player.EnchantedBy | TriggerZones$ Battlefield | Execute$ First | TriggerDescription$ Text.\n\
SVar:First:DB$ Token | TokenScript$ test_bell | SubAbility$ Next\n\
SVar:Next:DB$ Token | TokenScript$ test_bell | TokenOwner$ Player.Opponent+controlsCreature.attacking Player.EnchantedBy\nOracle:Text.";
const TOKENS: [(&str, &str); 1] = [(
    "test_bell",
    "Name:Test Bell\nManaCost:no cost\nTypes:Artifact\nOracle:",
)];
const SCOUT: &str = "Name:Test Mist Scout\nManaCost:0\nTypes:Creature Elf\nPT:1/1\nOracle:";
const SHIELD: &str = "Name:Test Ink Home\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Hexproof | Description$ Text.\nOracle:Text.";
const SAFE: &str = "Name:Test Ink Shelter\nManaCost:0\nTypes:Enchantment\nS:Mode$ Continuous | Affected$ You | AddKeyword$ Protection from everything | Description$ Text.\nOracle:Text.";
const FALL: &str = "Name:Test Seal Break\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent | SpellDescription$ Text.\nOracle:Text.";
const ECHO: &str = "Name:Test Seal Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Enchantment | SpellDescription$ Text.\nOracle:Text.";
const WALKER: &str = "Name:Test Mist Guard\nManaCost:3\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
fn scene(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(
            &[INK, CALL, SCOUT, SHIELD, SAFE, FALL, ECHO, WALKER],
            &TOKENS,
        ),
        702,
    );
    sc.turn(A, step);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc
}
#[test]
fn cr_303_4a_aura_spell_targets_a_player_and_enters_attached() {
    let mut sc = scene(Step::PrecombatMain);
    sc.card(B, Battlefield, "Test Ink Home");
    sc.card(A, Hand, BOOK);
    let mut s = Script::new(sc.build());
    s.cast(BOOK);
    assert_eq!(
        s.options(),
        [A, C].map(|p| OptionDesc::Target {
            target: Target::Player(p)
        })
    );
    s.target_player(C).pay().pass_all();
    let id = s.find(A, Battlefield, BOOK).unwrap();
    assert_eq!(s.st.object(id).attached_player, Some(C));
    assert!(s.st.object(id).attached_to.is_none());
    assert_eq!(
        s.count(|e| matches!(e,Event::AttachedToPlayer{aura,player}if *aura==id&&*player==C)),
        1
    );
    assert_eq!(
        player_view(&s.st, B)
            .battlefield
            .iter()
            .find(|o| o.id == id)
            .unwrap()
            .attached_player,
        Some(C)
    );
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.contains("Enchant player")
            && words.contains("Whenever enchanted player is attacked")
            && words
                .to_lowercase()
                .contains("each opponent attacking that player"),
        "{words}"
    );
}
#[test]
fn cr_303_4f_a_token_copy_chooses_without_targeting_but_respects_protection() {
    let mut sc = scene(Step::PrecombatMain);
    let original = sc.card(A, Battlefield, BOOK);
    sc.attach_to_player(original, A);
    sc.card(B, Battlefield, "Test Ink Home");
    sc.card(C, Battlefield, "Test Ink Shelter");
    sc.card(A, Hand, "Test Seal Echo");
    let mut s = Script::new(sc.build());
    s.cast("Test Seal Echo")
        .target_object(original)
        .pay()
        .pass_all();
    assert_eq!(s.kind(), ChoiceKind::AuraHost);
    assert_eq!(
        s.options(),
        [A, B].map(|player| OptionDesc::Player { player })
    );
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pick(
            "B",
            |_, o| matches!(o,OptionDesc::Player{player}if *player==B),
        );
        let copy =
            g.st.zones
                .battlefield
                .iter()
                .find(|&&id| g.st.object(id).is_token)
                .unwrap();
        assert_eq!(g.st.object(*copy).attached_player, Some(B));
        assert_eq!(g.st.object(original).attached_player, Some(A));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn cr_704_5m_gaining_protection_sends_the_aura_to_its_owners_graveyard() {
    let mut sc = scene(Step::PrecombatMain);
    let id = sc.card(B, Battlefield, BOOK);
    sc.attach_to_player(id, A);
    sc.card(A, Hand, "Test Ink Shelter");
    let mut s = Script::new(sc.build());
    s.cast("Test Ink Shelter").pay().pass_all();
    assert!(s.find(B, Graveyard, BOOK).is_some());
}
fn attack(name: &str, owner: PlayerId, count: usize, walker: bool) -> (Script, ObjectId) {
    let mut sc = scene(Step::BeginningOfCombat);
    let id = sc.card(owner, Battlefield, name);
    sc.attach_to_player(id, B);
    let pw = sc.card(B, Battlefield, "Test Mist Guard");
    sc.counters(pw, CounterKind::LOYALTY, 4);
    let attackers: Vec<_> = (0..count)
        .map(|_| sc.card(A, Battlefield, "Test Mist Scout"))
        .collect();
    sc.card(A, Hand, "Test Seal Break");
    let mut s = Script::new(sc.build());
    s.pass_all();
    for attacker in attackers {
        let wanted = if walker {
            OptionDesc::AttackPlaneswalker {
                attacker,
                planeswalker: pw,
            }
        } else {
            OptionDesc::Attack {
                attacker,
                defender: B,
            }
        };
        s.pick("attack", |_, o| *o == wanted);
    }
    (s, id)
}
#[test]
fn cr_508_3_one_trigger_for_two_attackers_no_trigger_for_a_planeswalker() {
    let (s, _) = attack(BELL, C, 1, true);
    assert!(s.st.stack.is_empty());
    for owner in [A, B, C] {
        let (mut s, _) = attack(BELL, owner, 2, false);
        assert_eq!(s.st.stack.len(), 1);
        assert_eq!(s.st.stack[0].controller, owner);
        s.pass_all();
        for p in [A, B, C] {
            assert_eq!(
                s.find(p, Battlefield, "Test Bell").is_some(),
                p == owner || p == A
            );
        }
        assert_eq!(
            s.st.zones
                .battlefield
                .iter()
                .filter(|&&id| s.st.object(id).is_token)
                .count(),
            if owner == A { 1 } else { 2 }
        );
    }
}
#[test]
fn cr_608_2h_check_the_current_attackers_even_after_the_aura_leaves() {
    for remove_aura in [true, false] {
        let (mut s, id) = attack(BOOK, C, 1, false);
        let scout = s.find(A, Battlefield, "Test Mist Scout").unwrap();
        s.cast("Test Seal Break")
            .target_object(if remove_aura { id } else { scout })
            .pay()
            .pass_all()
            .pass_all();
        assert_eq!(s.st.zones.hands[A.index()].len(), usize::from(remove_aura));
        assert!(s.st.zones.hands[B.index()].is_empty());
        assert_eq!(s.st.zones.hands[C.index()].len(), 1);
    }
}
#[test]
fn mismatched_aura_recipients_or_attacks_are_blocked() {
    for bad in [
        INK.replace("Enchant:Player", "Enchant:Creature"),
        INK.replace("Defined$ You", "Defined$ Opponent"),
        INK.replace(
            "Player.Opponent+controlsCreature",
            "Player+controlsCreature",
        ),
        INK.replace("Player.EnchantedBy", "Planeswalker.EnchantedBy"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

// D-1102. Keep the active player, Aura controller and host separate.
const PACT: &str = "Name:Test Mist Pact\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Opponent\n\
T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ Opponent.EnchantedBy | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.\n\
SVar:Read:DB$ Draw | Defined$ TriggeredPlayer & You | NumCards$ 2\n\
T:Mode$ AttackersDeclared | AttackingPlayer$ You | AttackedTarget$ Player.EnchantedBy,Planeswalker.EnchantedPlayerCtrl | Execute$ End | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
T:Mode$ AttackersDeclared | AttackingPlayer$ Player.EnchantedBy | AttackedTarget$ You,Planeswalker.YouCtrl | Execute$ End | Secondary$ True | TriggerZones$ Battlefield | TriggerDescription$ Text.\n\
SVar:End:DB$ Sacrifice\nOracle:Text.";
const DAWN: &str = "Name:Test Mist Dawn\nManaCost:0\nTypes:Enchantment Aura\nK:Enchant:Player\n\
T:Mode$ Phase | Phase$ Main2 | ValidPlayer$ Player.EnchantedBy | TriggerZones$ Battlefield | Execute$ Rise | TriggerDescription$ Text.\n\
SVar:Rise:DB$ AddPhase | ExtraPhase$ Beginning\nOracle:Text.";
const SIEGE: &str = "Name:Test Mist Siege\nManaCost:1\nTypes:Battle Siege\nDefense:3\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Mist Sage\nManaCost:no cost\nColors:blue\nTypes:Creature Wizard\nPT:1/2\nOracle:";

fn mist(step: Step) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[PACT, DAWN, SIEGE, WALKER, SCOUT, FALL], &[]),
        1102,
    );
    sc.turn(A, step);
    for p in [A, B, C] {
        sc.library(p, "Forest", 8);
    }
    sc
}

#[test]
fn only_the_enchanted_end_step_causes_a_joint_draw_in_turn_order_even_after_departure() {
    for host in [A, C] {
        let mut sc = mist(Step::PostcombatMain);
        let aura = sc.card(B, Battlefield, "Test Mist Pact");
        sc.attach_to_player(aura, host);
        sc.card(A, Hand, "Test Seal Break");
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(aura)).join(" ");
        assert!(
            text.contains("enchanted opponent's end step")
                && text.contains("you and that player each draw two cards")
                && text.contains("attack enchanted opponent or a planeswalker")
                && text.contains("attacks you or a planeswalker"),
            "{text}"
        );
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        if host != A {
            assert!(s.st.stack.is_empty());
            continue;
        }
        assert_eq!(s.st.stack.len(), 1);
        s.cast("Test Seal Break").target_object(aura).pass_all();
        assert!(s.find(B, Graveyard, "Test Mist Pact").is_some());
        s.st = load_json(&save_json(&s.st)).unwrap();
        s.pass_all();
        let drew = s
            .events
            .iter()
            .filter_map(|e| {
                if let Event::Drew { player, .. } = e {
                    Some(*player)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        assert_eq!(drew, [A, A, B, B]);
    }
}

#[test]
fn attacking_a_player_and_their_planeswalker_is_one_declaration_between_the_two_participants() {
    for (controller, host, defender, trigger) in [
        (A, B, B, true),
        (B, A, B, true),
        (A, C, B, false),
        (B, C, B, false),
        (C, B, B, false),
        (B, A, C, false),
    ] {
        for both in [false, true] {
            let mut sc = mist(Step::BeginningOfCombat);
            let aura = sc.card(controller, Battlefield, "Test Mist Pact");
            sc.attach_to_player(aura, host);
            let walker = sc.card(defender, Battlefield, "Test Mist Guard");
            sc.counters(walker, CounterKind::LOYALTY, 4);
            let first = sc.card(A, Battlefield, "Test Mist Scout");
            let second = both.then(|| sc.card(A, Battlefield, "Test Mist Scout"));
            let mut s = Script::new(sc.build());
            s.pass_all();
            s.pick("attack walker", |_, o| {
                *o == OptionDesc::AttackPlaneswalker {
                    attacker: first,
                    planeswalker: walker,
                }
            });
            if let Some(attacker) = second {
                s.pick("attack player", |_, o| {
                    *o == OptionDesc::Attack { attacker, defender }
                });
            }
            assert_eq!(s.st.stack.len(), usize::from(trigger));
            if trigger {
                assert_eq!(s.st.stack[0].controller, controller);
                s.pass_all();
                assert!(s.find(controller, Graveyard, "Test Mist Pact").is_some());
            }
        }
    }
}
#[test]
fn a_battle_protected_by_the_enchanted_opponent_is_not_a_qualifying_attack() {
    let mut sc = mist(Step::BeginningOfCombat);
    let aura = sc.card(A, Battlefield, "Test Mist Pact");
    sc.attach_to_player(aura, B);
    let battle = sc.card(C, Battlefield, "Test Mist Siege");
    sc.counters(battle, CounterKind::DEFENSE, 3);
    let attacker = sc.card(A, Battlefield, "Test Mist Scout");
    let mut s = Script::new(sc.build());
    s.pick("protector", |_, o| *o == OptionDesc::Player { player: B })
        .pass_all()
        .pick("attack battle", |_, o| {
            *o == OptionDesc::AttackBattle { attacker, battle }
        });
    assert!(s.st.stack.is_empty());
}

#[test]
fn an_enchanted_postcombat_main_adds_a_beginning_only_on_the_hosts_turn() {
    for host in [A, C] {
        let mut sc = mist(Step::BeginningOfCombat);
        let aura = sc.card(B, Battlefield, "Test Mist Dawn");
        sc.attach_to_player(aura, host);
        let land = sc.card(A, Battlefield, "Forest");
        sc.tapped(land);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(aura)).join(" ");
        assert!(
            text.contains("enchanted player's postcombat main phase")
                && text.contains("additional beginning phase"),
            "{text}"
        );
        for _ in 0..30 {
            if s.st.turn.step == Step::End {
                break;
            }
            match s.kind() {
                ChoiceKind::Priority => s.pass(),
                ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                    s.respond(engine_core::Response::Pick(vec![]))
                }
                k => panic!("unexpected {k:?}"),
            };
        }
        assert_eq!(s.st.turn.step, Step::End);
        assert_eq!(s.st.object(land).tapped, host != A);
        assert_eq!(
            s.count(|e| matches!(e, Event::StepBegan { step: Step::Upkeep })),
            usize::from(host == A)
        );
        assert_eq!(
            s.count(|e| matches!(e, Event::Drew { player: A, .. })),
            usize::from(host == A)
        );
    }
}

#[test]
fn attachment_restrictions_and_both_sides_of_the_declaration_filter_are_required() {
    for bad in [
        PACT.replace("Enchant:Opponent", "Enchant:Creature"),
        PACT.replace("Planeswalker.EnchantedPlayerCtrl", "Planeswalker.YouCtrl"),
        PACT.replace(
            "AttackingPlayer$ Player.EnchantedBy",
            "AttackingPlayer$ Player.EnchantedBy+Other",
        ),
        DAWN.replace("Enchant:Player", "Enchant:Creature"),
        DAWN.replace("Phase$ Main2", "Phase$ Upkeep"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn an_enchanted_upkeep_and_draw_step_act_on_the_active_player() {
    let watch = "Name:Test Mist Ledger\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Player\n\
T:Mode$ Phase | Phase$ Upkeep | ValidPlayer$ Player.EnchantedBy | TriggerZones$ Battlefield | Execute$ Tax | TriggerDescription$ Text.\n\
SVar:Tax:DB$ Sacrifice | Defined$ TriggeredPlayer | SacValid$ Creature,Planeswalker | RememberSacrificed$ True | SubAbility$ Lost\n\
SVar:Lost:DB$ LoseLife | Defined$ TriggeredPlayer | LifeAmount$ 3 | ConditionCheckSVar$ N | ConditionSVarCompare$ EQ0 | SubAbility$ Clear\n\
SVar:N:Remembered$Amount\n\
SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
T:Mode$ Phase | Phase$ Draw | ValidPlayer$ Player.EnchantedBy | TriggerZones$ Battlefield | Execute$ Read | TriggerDescription$ Text.\n\
SVar:Read:DB$ Draw | Defined$ TriggeredPlayer | NumCards$ 3\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[watch], &[]),
        1102,
    );
    sc.turn(A, Step::End);
    sc.library(B, "Forest", 8);
    let aura = sc.card(A, Battlefield, "Test Mist Ledger");
    sc.attach_to_player(aura, B);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    s.pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (40, 37));
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Draw);
    assert_eq!(s.st.zones.hands[B.index()].len(), 1);
    s.pass_all();
    assert_eq!(s.st.zones.hands[B.index()].len(), 4);
    assert!(s.st.zones.hands[A.index()].is_empty());
}
