=== k442 probe solo 2026-12-18T17:13:42+0800 ===
bin md5=b06447d48c8b713b3479847a564e0519 (behavior probe——no fix bytes, current channel behavior record)
git HEAD: 2f77c985a docs(goal): k439 16:59 事故落库——兄弟 checkout 清扫刀面字节出树＋守望器 v5 外席串行门＋judge bin marker 硬门＋k441 撞号记档
Fail dom/zz-k442-ns-attr-probe.html :: P1 style ch: want gaNS(null)/ga/cssom = color:green/green/green
  assert_equals: gaNS(null) expected "color: green" but got "color: red"
Pass dom/zz-k442-ns-attr-probe.html :: P2 style storage shape: attr count
Fail dom/zz-k442-ns-attr-probe.html :: P3 id ch: getElementById owner/unrelated = want 1/1
  assert_true: id lookup owner-found/unrel-null = true/false expected true got false
Fail dom/zz-k442-ns-attr-probe.html :: P4 slot ch: ns slot must not assign
  assert_true: slot ch: slot/assignedSlot/assignedNodes = "target"/false/1 want ""/true/0 expected true got false
Pass dom/zz-k442-ns-attr-probe.html :: P5 setAttributeNodeNS: replace by (ns,local), position kept
Fail dom/zz-k442-ns-attr-probe.html :: P6 setAttributeNode: qname match replaces ns attr (count 1)
  assert_true: setAttributeNode by qname crosses ns: count=2 p:id="plain" (urn:t p:id replaced) expected true got false
Fail dom/zz-k442-ns-attr-probe.html :: P7 adoptNode: ns Attr ownerDocument flips to adopting doc
  assert_true: adoptNode flips ns attr ownerDocument: false expected true got false
Fail dom/zz-k442-ns-attr-probe.html :: P8 tagName: uppercase recomputed per current document
  assert_true: tagName adopt into XML doc: before=T after=T want T->t expected true got false
TALLY P=2 F=6
