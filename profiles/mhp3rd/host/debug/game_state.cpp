#include "debug/game_state.hpp"

#include "debug/debug_tools.hpp"
#include "debug/quest_start.hpp"
#include "camera/lock_on.hpp"
#include "game/guest_ram.hpp"

#include <algorithm>
#include <array>
#include <cstring>
#include <cstdio>
#include <cstdlib>
#include <set>
#include <sstream>
#include <bit>
#include <cmath>

namespace mhp3rd::debug {
namespace p3rd {
namespace {

std::uint32_t item_slot(std::uint32_t slot) {
    return kItemBox + slot * 4u;
}
std::uint32_t equipment_slot(std::uint32_t slot) {
    return kEquipmentBox + slot * kEquipmentRecord;
}

} // namespace

ItemInfo item_info(const Ram &ram, std::uint16_t id) {
    ItemInfo info;
    const std::uint32_t at = kItemData + static_cast<std::uint32_t>(id) * kItemRecord;
    if (!ram.contains(at, kItemRecord)) return info;
    info.category = ram.load8(at + 4u);
    info.rarity = ram.load8(at + 5u);
    info.carry = ram.load8(at + 6u);
    info.use = ram.load8(at + 7u);
    info.buy = read32(ram, at + 12u);
    info.sell = read32(ram, at + 16u);
    return info;
}

ItemGroup item_group(const ItemInfo &info) {
    switch (info.category) {
    case 1:
        return ItemGroup::Ammo;
    case 3:
        return ItemGroup::Decoration;
    case 0:
        if (info.use != 0u) return ItemGroup::Consumable;
        // Materials stack to 99 in the pouch and are not used from it.
        return info.carry == kMostPerStack ? ItemGroup::Material : ItemGroup::Other;
    default:
        return ItemGroup::Other;
    }
}

const char *group_name(ItemGroup group) {
    switch (group) {
    case ItemGroup::Material:
        return "Material";
    case ItemGroup::Consumable:
        return "Consumable";
    case ItemGroup::Ammo:
        return "Ammo";
    case ItemGroup::Decoration:
        return "Decoration";
    default:
        return "Other";
    }
}

std::vector<Item> item_list(const Ram &ram) {
    std::vector<Item> items;
    const std::vector<std::string> names = text_table(ram, kTextBlock, kItemNameTable);
    // Id 0 is the empty slot.
    for (std::size_t id = 1; id < names.size(); ++id) {
        if (names[id].empty()) continue;
        const auto item_id = static_cast<std::uint16_t>(id);
        items.push_back({item_id, names[id], item_group(item_info(ram, item_id))});
    }
    return items;
}

std::vector<ItemStack> item_box(const Ram &ram) {
    std::vector<ItemStack> box(kItemBoxSlots);
    for (std::uint32_t i = 0; i < kItemBoxSlots; ++i)
        box[i] = {ram.load16(item_slot(i)), ram.load16(item_slot(i) + 2u)};
    return box;
}

std::uint32_t box_count(const Ram &ram, std::uint16_t id) {
    std::uint32_t total = 0u;
    for (const ItemStack &s : item_box(ram))
        if (s.id == id) total += s.count;
    return total;
}

std::uint32_t free_item_slots(const Ram &ram) {
    std::uint32_t free = 0u;
    for (const ItemStack &s : item_box(ram))
        if (s.id == 0u) ++free;
    return free;
}

std::uint32_t give_item(Ram &ram, std::uint16_t id, std::uint32_t count) {
    if (id == 0u || count == 0u) return 0u;
    std::uint32_t left = count;
    // Top up the item's own stacks first.
    for (std::uint32_t i = 0; i < kItemBoxSlots && left > 0u; ++i) {
        if (ram.load16(item_slot(i)) != id) continue;
        const std::uint16_t have = ram.load16(item_slot(i) + 2u);
        if (have >= kMostPerStack) continue;
        const std::uint32_t add = std::min<std::uint32_t>(left, kMostPerStack - have);
        ram.store16(item_slot(i) + 2u, static_cast<std::uint16_t>(have + add));
        left -= add;
    }
    for (std::uint32_t i = 0; i < kItemBoxSlots && left > 0u; ++i) {
        if (ram.load16(item_slot(i)) != 0u) continue;
        const std::uint32_t add = std::min<std::uint32_t>(left, kMostPerStack);
        ram.store16(item_slot(i), id);
        ram.store16(item_slot(i) + 2u, static_cast<std::uint16_t>(add));
        left -= add;
    }
    return count - left;
}

std::uint32_t remove_item(Ram &ram, std::uint16_t id) {
    if (id == 0u) return 0u;
    std::uint32_t removed = 0u;
    for (std::uint32_t i = 0; i < kItemBoxSlots; ++i) {
        if (ram.load16(item_slot(i)) != id) continue;
        removed += ram.load16(item_slot(i) + 2u);
        ram.store16(item_slot(i), 0u);
        ram.store16(item_slot(i) + 2u, 0u);
    }
    return removed;
}

std::uint32_t fill_materials(Ram &ram, std::uint16_t count) {
    std::set<std::uint16_t> held;
    for (const ItemStack &s : item_box(ram))
        if (s.id != 0u) held.insert(s.id);
    std::uint32_t kinds = 0u;
    for (const Item &item : item_list(ram)) {
        if (item.group != ItemGroup::Material || held.count(item.id) != 0u) continue;
        if (give_item(ram, item.id, count) == 0u) break; // the box is full
        ++kinds;
    }
    return kinds;
}

std::vector<std::optional<Equipment>> equipment_box(const Ram &ram) {
    std::vector<std::optional<Equipment>> box(kEquipmentBoxSlots);
    for (std::uint32_t i = 0; i < kEquipmentBoxSlots; ++i) {
        const std::uint32_t at = equipment_slot(i);
        if (ram.load8(at) == 0u) continue;
        box[i] = Equipment{ram.load8(at + 1u), ram.load16(at + 2u), ram.load16(at + 4u)};
    }
    return box;
}

std::uint32_t free_equipment_slots(const Ram &ram) {
    std::uint32_t free = 0u;
    for (std::uint32_t i = 0; i < kEquipmentBoxSlots; ++i)
        if (ram.load8(equipment_slot(i)) == 0u) ++free;
    return free;
}

std::optional<std::uint32_t> give_equipment(Ram &ram, std::uint8_t kind, std::uint16_t id) {
    if (equipment_kind(kind) == nullptr || id == 0u) return std::nullopt;
    for (std::uint32_t i = 0; i < kEquipmentBoxSlots; ++i) {
        const std::uint32_t at = equipment_slot(i);
        if (ram.load8(at) != 0u) continue;
        for (std::uint32_t b = 4u; b < kEquipmentRecord; b += 2u) ram.store16(at + b, 0u);
        ram.store16(at + 2u, id);
        ram.store8(at + 1u, kind);
        ram.store8(at, 1u);
        return i;
    }
    return std::nullopt;
}

bool on_quest(const Ram &ram) {
    // The overlay header: "MWo3", its load address at +8, its name at +32.
    if (!ram.contains(kTaskSlot, 64u) || ram.load32(kTaskSlot) != 0x336F574Du ||
        ram.load32(kTaskSlot + 8u) != kTaskSlot)
        return false;
    return read_text(ram, kTaskSlot + 32u) == "game_task.ovl";
}

std::vector<Monster> monsters(const Ram &ram) {
    std::vector<Monster> out;
    if (!on_quest(ram)) return out;
    for (std::uint32_t i = 0; i < kMonsterSlots; ++i) {
        const std::uint32_t at = ram.load32(kMonsterTable + i * 4u);
        if (at < 0x08800000u || !ram.contains(at, kMonsterMostHealth + 2u)) continue;
        Monster m{at, ram.load8(at + kMonsterKind), static_cast<std::int16_t>(ram.load16(at + kMonsterHealth)),
            static_cast<std::int16_t>(ram.load16(at + kMonsterMostHealth))};
        if (m.most <= 0) continue; // a companion, or not spawned yet
        out.push_back(m);
    }
    return out;
}

std::string monster_name(const Ram &ram, std::uint8_t kind) {
    if (kind >= kMonsterKinds) return "Monster " + std::to_string(kind);
    const std::string name = text_entry(ram, kTextBlock, kMonsterNameTable, kMonsterNameFirst + kind);
    return !name.empty() ? name : "Monster " + std::to_string(kind);
}

std::uint32_t money(const Ram &ram) {
    return ram.load32(kMoney);
}
void set_money(Ram &ram, std::uint32_t zenny) {
    ram.store32(kMoney, std::min(zenny, kMostMoney));
}

} // namespace p3rd

namespace {
std::uint32_t number(const std::string &text) {
    return static_cast<std::uint32_t>(std::strtoll(text.c_str(), nullptr, 0));
}
} // namespace

namespace {
float load_float(const Ram &ram, std::uint32_t at) {
    return std::bit_cast<float>(ram.load32(at));
}
void store_float(Ram &ram, std::uint32_t at, float value) {
    ram.store32(at, std::bit_cast<std::uint32_t>(value));
}
std::string decimal(float value) {
    char text[32];
    std::snprintf(text, sizeof(text), "%.1f", value);
    return text;
}
std::string hex32(std::uint32_t value) {
    char text[16];
    std::snprintf(text, sizeof(text), "0x%08X", value);
    return text;
}
bool code_pointer(std::uint32_t value) {
    return value >= 0x08804000u && value < 0x0A400000u && (value & 3u) == 0u;
}
// The bytes of an actor the tools read: up to a monster's health.
constexpr std::uint32_t kActorExtent = p3rd::kMonsterHealth + 2u;
std::string count(std::size_t n, const char *thing) {
    return std::to_string(n) + " " + thing + (n == 1u ? "" : "s");
}
bool actor_like(const Ram &ram, std::uint32_t at) {
    using namespace p3rd;
    if (!ram.contains(at, kActorExtent)) return false;
    const std::uint32_t vtable = ram.load32(at);
    if (!code_pointer(vtable) || !ram.contains(vtable, 16u)) return false;
    for (std::uint32_t i = 0; i < 4u; ++i)
        if (!code_pointer(ram.load32(vtable + i * 4u))) return false;
    for (std::uint32_t i = 0; i < 3u; ++i) {
        const float world = load_float(ram, at + kActorWorldPosition + i * 4u);
        const float physics = load_float(ram, at + kActorPosition + i * 4u);
        if (!std::isfinite(world) || !std::isfinite(physics) || std::fabs(physics) > 100000.0f ||
            std::fabs(world - physics) > 50.0f)
            return false;
    }
    return std::fabs(load_float(ram, at + kActorPosition)) + std::fabs(load_float(ram, at + kActorPosition + 8u)) >
        1.0f;
}
void place(Ram &ram, std::uint32_t at, const std::array<float, 3> &where) {
    using namespace p3rd;
    for (const std::uint32_t offset : {kActorWorldPosition, kActorPosition, kActorPreviousPosition})
        for (std::uint32_t i = 0; i < 3u; ++i) store_float(ram, at + offset + i * 4u, where[i]);
}
struct HeldActor {
    std::uint32_t address{};
    std::uint32_t vtable{};
    std::array<float, 3> where{};
    // The hunter's area when it was held: another area's actors are not it.
    std::uint8_t area{};
};
std::vector<HeldActor> &held_actors() {
    static std::vector<HeldActor> held;
    return held;
}
} // namespace

namespace p3rd {
std::vector<std::uint32_t> actors_near(const Ram &ram, float radius) {
    std::vector<std::uint32_t> found;
    const float x = load_float(ram, kHunter + kActorPosition);
    const float z = load_float(ram, kHunter + kActorPosition + 8u);
    const std::uint8_t area = ram.load8(kHunter + kActorArea);
    for (std::uint32_t at = 0x09000000u; ram.contains(at, kActorExtent); at += 16u) {
        if (at == kHunter || ram.load8(at + kActorArea) != area || !actor_like(ram, at)) continue;
        if (std::hypot(load_float(ram, at + kActorPosition) - x, load_float(ram, at + kActorPosition + 8u) - z) <=
            radius)
            found.push_back(at);
    }
    return found;
}
} // namespace p3rd

bool cheat_command(const std::vector<std::string> &args, HeldCheats &cheats) {
    if (args.size() != 2u || (args[1] != "on" && args[1] != "off")) return false;
    const bool on = args[1] == "on";
    if (args[0] == "health")
        cheats.health = on;
    else if (args[0] == "stamina")
        cheats.stamina = on;
    else if (args[0] == "timer")
        cheats.timer = on;
    else if (args[0] == "onehit")
        cheats.one_hit = on;
    else
        return false;
    return true;
}

void held_actors_frame(Ram &ram) {
    auto &held = held_actors();
    if (!p3rd::on_quest(ram)) {
        held.clear();
        return;
    }
    const std::uint8_t area = ram.load8(p3rd::kHunter + p3rd::kActorArea);
    std::erase_if(held, [&](const HeldActor &h) {
        return !ram.contains(h.address, kActorExtent) || ram.load32(h.address) != h.vtable || h.area != area;
    });
    for (const HeldActor &h : held) place(ram, h.address, h.where);
}

void release_held_actors() {
    held_actors().clear();
}

std::size_t held_actor_count() {
    return held_actors().size();
}

bool game_command(Ram &ram, const std::string &command, const std::vector<std::string> &args,
    std::vector<std::string> &out) {
    using namespace p3rd;
    const auto arg = [&](std::size_t i, std::uint32_t fallback = 0u) {
        return i < args.size() ? number(args[i]) : fallback;
    };
    if (command == "state") {
        out.push_back("character: " + (character_loaded(ram) ? hunter_name(ram) : std::string("(none)")) + ", zenny " +
            std::to_string(money(ram)) + ", free item slots " + std::to_string(free_item_slots(ram)) +
            ", free equipment slots " + std::to_string(free_equipment_slots(ram)) + ", items named " +
            std::to_string(item_list(ram).size()));
    } else if (command == "money") {
        set_money(ram, arg(0));
        out.push_back("zenny now " + std::to_string(money(ram)));
    } else if (command == "give") {
        const auto id = static_cast<std::uint16_t>(arg(0));
        const std::uint32_t given = give_item(ram, id, arg(1, 1u));
        out.push_back("gave " + std::to_string(given) + " of item " + std::to_string(id) + "; box holds " +
            std::to_string(box_count(ram, id)));
    } else if (command == "remove") {
        const auto id = static_cast<std::uint16_t>(arg(0));
        out.push_back("removed " + std::to_string(remove_item(ram, id)) + " of item " + std::to_string(id));
    } else if (command == "fillmats") {
        out.push_back("added " + std::to_string(fill_materials(ram, static_cast<std::uint16_t>(arg(0, 99u)))) +
            " kinds of material");
    } else if (command == "giveequip") {
        const auto kind = static_cast<std::uint8_t>(arg(0));
        const auto id = static_cast<std::uint16_t>(arg(1));
        const std::optional<std::uint32_t> slot = give_equipment(ram, kind, id);
        const std::vector<std::string> names = equipment_names(ram, kind);
        out.push_back(slot ? "equipment " + std::to_string(kind) + ":" + std::to_string(id) + " (" +
                    (id < names.size() ? names[id] : std::string("?")) + ") in slot " + std::to_string(*slot)
                           : std::string("no equipment given"));
    } else if (command == "item") {
        const auto id = static_cast<std::uint16_t>(arg(0));
        const std::vector<std::string> names = text_table(ram, kTextBlock, kItemNameTable);
        const ItemInfo info = item_info(ram, id);
        out.push_back("item " + std::to_string(id) + " " + (id < names.size() ? names[id] : std::string("?")) + ": " +
            group_name(item_group(info)) + ", rarity " + std::to_string(info.rarity) + ", carry " +
            std::to_string(info.carry) + ", in box " + std::to_string(box_count(ram, id)));
    } else if (command == "table") {
        const std::vector<std::string> t = text_table(ram, kTextBlock, static_cast<int>(arg(0)));
        out.push_back("table " + std::to_string(arg(0)) + ": " + std::to_string(t.size()) + " entries");
        for (std::size_t i = arg(1); i < t.size() && i < arg(1) + arg(2, 8u); ++i)
            out.push_back("  " + std::to_string(i) + " " + t[i]);
    } else if (command == "quest") {
        if (!on_quest(ram)) out.push_back("not on a quest");
        for (const std::string &line : quest_lines(ram)) out.push_back(line);
    } else if (command == "where" || command == "tp" || command == "actors" || command == "hold") {
        // Coordinates and radii: a word that is not a finite number spoils
        // the command rather than turning into 0.
        bool numbers{true};
        const auto real = [&](std::size_t i) {
            char *end = nullptr;
            const float value = std::strtof(args[i].c_str(), &end);
            if (end == args[i].c_str() || *end != '\0' || !std::isfinite(value)) numbers = false;
            return value;
        };
        if (!on_quest(ram)) {
            out.push_back("not on a quest");
        } else if (command == "where") {
            const std::uint32_t h = kHunter;
            out.push_back("hunter at " + decimal(load_float(ram, h + kActorPosition)) + " " +
                decimal(load_float(ram, h + kActorPosition + 4u)) + " " +
                decimal(load_float(ram, h + kActorPosition + 8u)) + ", previous height " +
                decimal(load_float(ram, h + kActorPreviousPosition + 4u)) + ", ground " +
                decimal(load_float(ram, h + kHunterGround)) + ", facing " + hex32(ram.load16(h + kHunterFacing)) +
                ", area " + std::to_string(ram.load8(h + kActorArea)) + ", action " +
                std::to_string(ram.load8(h + kHunterAction)) + ":" + std::to_string(ram.load8(h + kHunterAction + 1u)) +
                ":" + std::to_string(ram.load8(h + kHunterAction + 2u)) + ", airborne " +
                std::to_string(ram.load8(h + kHunterAirborne)) + ", health " +
                std::to_string(static_cast<std::int16_t>(ram.load16(kHealth))));
        } else if (command == "tp") {
            // tp X Y Z [FACING]
            const std::array<float, 3> where =
                args.size() < 3u ? std::array<float, 3>{} : std::array<float, 3>{real(0), real(1), real(2)};
            if (args.size() < 3u || !numbers) {
                out.push_back("usage: tp X Y Z [FACING]");
            } else {
                place(ram, kHunter, where);
                if (args.size() > 3u) {
                    ram.store16(kHunter + kHunterFacing, static_cast<std::uint16_t>(arg(3)));
                    ram.store16(kHunter + kHunterFacingCopy, static_cast<std::uint16_t>(arg(3)));
                }
                out.push_back(
                    "hunter moved to " + decimal(where[0]) + " " + decimal(where[1]) + " " + decimal(where[2]));
            }
        } else if (command == "actors") {
            // actors [RADIUS]
            const float x = load_float(ram, kHunter + kActorPosition);
            const float z = load_float(ram, kHunter + kActorPosition + 8u);
            const float radius = args.empty() ? 100000.0f : real(0);
            const auto found = numbers ? actors_near(ram, radius) : std::vector<std::uint32_t>{};
            if (!numbers) out.push_back("usage: actors [RADIUS]");
            for (const std::uint32_t a : found)
                out.push_back("actor " + hex32(a) + " vtable " + hex32(ram.load32(a)) + " kind " +
                    std::to_string(ram.load8(a + kMonsterKind)) + " at " +
                    decimal(load_float(ram, a + kActorPosition)) + " " +
                    decimal(load_float(ram, a + kActorPosition + 4u)) + " " +
                    decimal(load_float(ram, a + kActorPosition + 8u)) + ", " +
                    decimal(std::hypot(
                        load_float(ram, a + kActorPosition) - x, load_float(ram, a + kActorPosition + 8u) - z)) +
                    " away, health " + std::to_string(static_cast<std::int16_t>(ram.load16(a + kMonsterHealth))));
            if (numbers) out.push_back(count(found.size(), "actor"));
        } else {
            // hold all RADIUS X Y Z | hold ADDRESS X Y Z
            const bool all = !args.empty() && args[0] == "all";
            const std::size_t first = all ? 2u : 1u;
            const bool shaped = args.size() == first + 3u;
            const std::array<float, 3> where =
                shaped ? std::array<float, 3>{real(first), real(first + 1u), real(first + 2u)} : std::array<float, 3>{};
            const float radius = shaped && all ? real(1) : 0.0f;
            if (!shaped || !numbers) {
                out.push_back("usage: hold all RADIUS X Y Z | hold ADDRESS X Y Z");
            } else {
                std::vector<std::uint32_t> targets;
                if (all)
                    targets = actors_near(ram, radius);
                else if (actor_like(ram, arg(0)))
                    targets.push_back(arg(0));
                // Holding an actor again moves where it is kept.
                std::size_t added = 0u;
                const std::uint8_t area = ram.load8(kHunter + kActorArea);
                for (const std::uint32_t t : targets) {
                    auto &held = held_actors();
                    const auto known =
                        std::find_if(held.begin(), held.end(), [t](const HeldActor &h) { return h.address == t; });
                    if (known != held.end()) {
                        *known = {t, ram.load32(t), where, area};
                    } else {
                        held.push_back({t, ram.load32(t), where, area});
                        ++added;
                    }
                }
                held_actors_frame(ram);
                out.push_back(std::to_string(added) + " more held, " + std::to_string(held_actor_count()) +
                    " in all, at " + decimal(where[0]) + " " + decimal(where[1]) + " " + decimal(where[2]));
            }
        }
    } else if (command == "release") {
        out.push_back("released " + count(held_actor_count(), "actor"));
        release_held_actors();
    } else if (command == "monsterhp") {
        // monsterhp N: every monster's health to N (at least 1).
        const auto hp = static_cast<std::uint16_t>(std::max<std::uint32_t>(arg(0, 1u), 1u));
        std::size_t changed = 0u;
        for (const Monster &m : monsters(ram)) {
            ram.store16(m.address + kMonsterHealth, hp);
            ++changed;
        }
        out.push_back("set " + std::to_string(changed) + " monsters to " + std::to_string(hp) + " health");
    } else {
        return false;
    }
    return true;
}

void held_cheats_frame(Ram &ram, const HeldCheats &cheats) {
    using namespace p3rd;
    static std::optional<std::uint32_t> frozen_time;
    if (!on_quest(ram)) {
        frozen_time.reset();
        return;
    }
    if (cheats.health) {
        const std::uint16_t most = ram.load16(kMostHealth);
        if (most > 0u) {
            ram.store16(kHealth, most);
            ram.store16(kRecoverableHealth, most);
        }
    }
    if (cheats.stamina) {
        const float most = static_cast<float>(ram.load16(kMostStamina));
        std::uint32_t bits = 0u;
        static_assert(sizeof(bits) == sizeof(most));
        std::memcpy(&bits, &most, sizeof(bits));
        if (most > 0.0f) ram.store32(kStamina, bits);
    }
    if (cheats.timer) {
        if (!frozen_time) frozen_time = ram.load32(kQuestTimeLeft);
        ram.store32(kQuestTimeLeft, *frozen_time);
    } else {
        frozen_time.reset();
    }
    if (cheats.one_hit)
        for (const Monster &m : monsters(ram))
            if (m.health > 1) ram.store16(m.address + kMonsterHealth, 1u);
}

std::vector<std::string> quest_lines(const Ram &ram) {
    using namespace p3rd;
    std::vector<std::string> lines;
    if (!on_quest(ram)) return lines;
    const std::uint32_t left = ram.load32(kQuestTimeLeft) / 30u;
    char clock[32];
    std::snprintf(
        clock, sizeof(clock), "%u:%02u left of %u min", left / 60u, left % 60u, ram.load32(kQuestTimeLimit) / 1800u);
    lines.push_back(std::string("Time ") + clock);
    lines.push_back("Hunter health " + std::to_string(static_cast<std::int16_t>(ram.load16(kHealth))) + "/" +
        std::to_string(ram.load16(kMostHealth)));
    for (const Monster &m : monsters(ram))
        lines.push_back(monster_name(ram, m.kind) + " " + std::to_string(m.health) + "/" + std::to_string(m.most));
    return lines;
}

} // namespace mhp3rd::debug
