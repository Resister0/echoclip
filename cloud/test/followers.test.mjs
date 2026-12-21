import test from "node:test";
import assert from "node:assert/strict";
import { listOf, askLists, LISTS_CAME } from "../src/followers.js";

test("a follower list names the people who said yes and counts the rest", () => {
  const l = listOf(5, [{ handle: "ana", name: "Ana", avatar: 3, color: "#112233" }, { handle: "bo", name: "", avatar: 0, color: "red" }]);
  assert.equal(l.total, 5);
  assert.equal(l.hidden, 3);
  assert.deepEqual(l.people[0], { handle: "ana", name: "Ana", avatar: "/u/ana/avatar.jpg?v=3", color: "#112233" });
  assert.equal(l.people[1].name, "bo", "no display name: the @name");
  assert.equal(l.people[1].avatar, "");
  assert.equal(l.people[1].color, "#6a4cf5", "a colour that isn't #rrggbb never reaches the page's style");
  assert.deepEqual(listOf(0, []), { total: 0, people: [], hidden: 0 });
});

test("the follower-lists notice is only for profiles made before the lists came", () => {
  assert.equal(askLists({ fshow: null, created: LISTS_CAME - 86400 }), true);
  assert.equal(askLists({ fshow: null, created: LISTS_CAME + 60 }), false);   // a new profile without an answer
  assert.equal(askLists({ fshow: 0, created: LISTS_CAME - 86400 }), false);
  assert.equal(askLists({ fshow: 1, created: LISTS_CAME - 86400 }), false);
  assert.equal(askLists(null), false);
});
