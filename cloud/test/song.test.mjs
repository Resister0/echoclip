// The profile song: only real song links from three sites, nothing else can get into the player's address.
import { test } from "node:test";
import assert from "node:assert/strict";
import { linkOf, songFrame, songHtml, songLink, songOf } from "../src/song.js";
import { sniff } from "../src/look.js";

const esc = (s) => String(s).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

test("song links from Spotify, SoundCloud and YouTube", () => {
  assert.deepEqual(songLink("https://open.spotify.com/track/4uLU6hMCjMI75M1A2tKUQC?si=abc"), { site: "spotify", id: "track/4uLU6hMCjMI75M1A2tKUQC" });
  assert.deepEqual(songLink("https://open.spotify.com/intl-de/album/1ATL5GLyefJaxhQzSPVrLX"), { site: "spotify", id: "album/1ATL5GLyefJaxhQzSPVrLX" });
  assert.deepEqual(songLink("https://soundcloud.com/some-artist/a-song?in=x"), { site: "soundcloud", id: "some-artist/a-song" });
  assert.deepEqual(songLink("https://m.soundcloud.com/some-artist/sets/best"), { site: "soundcloud", id: "some-artist/sets/best" });
  assert.deepEqual(songLink("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=10"), { site: "youtube", id: "dQw4w9WgXcQ" });
  assert.deepEqual(songLink("https://youtu.be/dQw4w9WgXcQ"), { site: "youtube", id: "dQw4w9WgXcQ" });
  assert.deepEqual(songLink("https://music.youtube.com/watch?v=dQw4w9WgXcQ"), { site: "youtube", id: "dQw4w9WgXcQ" });
});

test("anything else is turned down", () => {
  for (const x of ["", "hello", "javascript:alert(1)", "https://evil.example/track/4uLU6hMCjMI75M1A2tKUQC", "https://open.spotify.com/artist/4uLU6hMCjMI75M1A2tKUQC",
    "https://soundcloud.com/discover/x", "https://soundcloud.com/a\"b/c", "https://on.soundcloud.com/abc", "https://youtube.com/watch?v=short", "https://youtube.com/@someone"])
    assert.equal(songLink(x), null, x);
});

test("a kept song is checked again when it's read", () => {
  assert.deepEqual(songOf({ site: "youtube", id: "dQw4w9WgXcQ", title: "Hi" }), { site: "youtube", id: "dQw4w9WgXcQ", title: "Hi" });
  assert.deepEqual(songOf({ site: "youtube", id: "x\"><script>", title: "Hi" }), { site: "", id: "", title: "Hi" });
  assert.equal(songOf({ site: "spotify", id: "../../x" }), null);
  assert.equal(linkOf({ site: "soundcloud", id: "a/b" }), "https://soundcloud.com/a/b");
});

test("players come only from the three player sites", () => {
  assert.match(songFrame({ site: "spotify", id: "track/4uLU6hMCjMI75M1A2tKUQC" }).src, /^https:\/\/open\.spotify\.com\/embed\/track\//);
  assert.match(songFrame({ site: "soundcloud", id: "a/b" }).src, /^https:\/\/w\.soundcloud\.com\/player\/\?url=https%3A%2F%2Fsoundcloud\.com%2Fa%2Fb/);
  assert.match(songFrame({ site: "youtube", id: "dQw4w9WgXcQ" }).src, /^https:\/\/www\.youtube-nocookie\.com\/embed\/dQw4w9WgXcQ/);
});

test("the row: nothing loads before a press, an upload wins, names are escaped", () => {
  const link = songHtml({ site: "youtube", id: "dQw4w9WgXcQ", title: "<b>x</b>" }, "", esc);
  assert.match(link, /data-frame=/);
  assert.doesNotMatch(link, /<iframe|<audio|<b>x/);
  assert.match(songHtml({ site: "", id: "", title: "Mine" }, "/u/a/song?v=1", esc), /data-file="\/u\/a\/song\?v=1".*Mine/);
  assert.equal(songHtml({ site: "", id: "", title: "Mine" }, "", esc), "");
  assert.equal(songHtml(null, "", esc), "");
});

test("MP3 and WAV are told apart from pictures", () => {
  const b = (...x) => Uint8Array.from([...x, ...new Array(16).fill(0)]);
  assert.equal(sniff(b(0x49, 0x44, 0x33)), "audio/mpeg");
  assert.equal(sniff(b(0xff, 0xfb, 0x90)), "audio/mpeg");
  assert.equal(sniff(b(0xff, 0xd8, 0xff)), "image/jpeg");
  assert.equal(sniff(Uint8Array.from([..."RIFF"].map((c) => c.charCodeAt(0)).concat([0, 0, 0, 0], [..."WAVE"].map((c) => c.charCodeAt(0)), new Array(8).fill(0)))), "audio/wav");
});
