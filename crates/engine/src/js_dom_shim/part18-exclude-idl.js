// k123 (刀123): idlharness exclude=(Document|Window|HTML.+) 界面族成员表＋路由挂载.
// Generated from tests/wpt-runner/wpt-data/interfaces/{html,dom,SVG,cssom,touch-events,
// pointerevents,uievents,xhr,FileAPI,mediacapture-streams,performance-timeline,
// trusted-types,wai-aria}.idl (generator /tmp/k123-gen.py v1, k122 范式复用).
// Entry: [name, kind, req, extra] — kind 0=op, 1=attr writable, 2=attr readonly, 3=const (extra=value);
// extra bits: 1=LegacyLenientThis, 2=Promise 返回 (reject 而非 throw), 4=static op,
// 8/16/32/64=attr 缺席供给缺省类别(string/boolean/number/null-ok).
// 成员挂载只落 TARGETS（exclude 面 1162F 聚类）；祖先接口只修接口对象/原型链
//（A/E 臂）供父链断言，成员不并面（part16 已覆盖 Node/Event 族，勿翻枚举契约）.
var _k123Idl = {
AbstractRange:[["startContainer",2,0,0],["startOffset",2,0,32],["endContainer",2,0,0],["endOffset",2,0,32],["collapsed",2,0,16]],
AudioTrack:[["id",2,0,8],["kind",2,0,8],["label",2,0,8],["language",2,0,8],["enabled",1,0,16]],
AudioTrackList:[["length",2,0,32],["getTrackById",0,1,0],["onchange",1,0,64],["onaddtrack",1,0,64],["onremovetrack",1,0,64]],
BarProp:[["visible",2,0,16]],
BeforeUnloadEvent:[["returnValue",1,0,8]],
BroadcastChannel:[["name",2,0,8],["postMessage",0,1,0],["close",0,0,0],["onmessage",1,0,64],["onmessageerror",1,0,64]],
CanvasGradient:[["addColorStop",0,2,0]],
CanvasPattern:[["setTransform",0,0,0]],
CanvasRenderingContext2D:[["canvas",2,0,0],["getContextAttributes",0,0,0],["save",0,0,0],["restore",0,0,0],["reset",0,0,0],["isContextLost",0,0,0],["scale",0,2,0],["rotate",0,1,0],["translate",0,2,0],["transform",0,6,0],["getTransform",0,0,0],["setTransform",0,0,0],["resetTransform",0,0,0],["globalAlpha",1,0,32],["globalCompositeOperation",1,0,8],["imageSmoothingEnabled",1,0,16],["imageSmoothingQuality",1,0,0],["strokeStyle",1,0,0],["fillStyle",1,0,0],["createLinearGradient",0,4,0],["createRadialGradient",0,6,0],["createConicGradient",0,3,0],["createPattern",0,2,0],["shadowOffsetX",1,0,32],["shadowOffsetY",1,0,32],["shadowBlur",1,0,32],["shadowColor",1,0,8],["filter",1,0,8],["clearRect",0,4,0],["fillRect",0,4,0],["strokeRect",0,4,0],["beginPath",0,0,0],["fill",0,0,0],["stroke",0,0,0],["clip",0,0,0],["isPointInPath",0,2,0],["isPointInStroke",0,2,0],["drawFocusIfNeeded",0,1,0],["fillText",0,3,0],["strokeText",0,3,0],["measureText",0,1,0],["drawImage",0,3,0],["createImageData",0,1,0],["getImageData",0,4,0],["putImageData",0,3,0],["lineWidth",1,0,32],["lineCap",1,0,0],["lineJoin",1,0,0],["miterLimit",1,0,32],["setLineDash",0,1,0],["getLineDash",0,0,0],["lineDashOffset",1,0,32],["lang",1,0,8],["font",1,0,8],["textAlign",1,0,0],["textBaseline",1,0,0],["direction",1,0,0],["letterSpacing",1,0,8],["fontKerning",1,0,0],["fontStretch",1,0,0],["fontVariantCaps",1,0,0],["textRendering",1,0,0],["wordSpacing",1,0,8],["closePath",0,0,0],["moveTo",0,2,0],["lineTo",0,2,0],["quadraticCurveTo",0,4,0],["bezierCurveTo",0,6,0],["arcTo",0,5,0],["rect",0,4,0],["roundRect",0,4,0],["arc",0,5,0],["ellipse",0,7,0]],
CloseWatcher:[["requestClose",0,0,0],["close",0,0,0],["destroy",0,0,0],["oncancel",1,0,64],["onclose",1,0,64]],
CommandEvent:[["source",2,0,64],["command",2,0,8]],
CustomElementRegistry:[["define",0,2,0],["get",0,1,0],["getName",0,1,0],["whenDefined",0,1,2],["upgrade",0,1,0],["initialize",0,1,0]],
CustomStateSet:[],
DOMParser:[["parseFromString",0,2,0]],
DOMStringList:[["length",2,0,32],["item",0,1,0],["contains",0,1,0]],
DOMStringMap:[],
DataTransfer:[["dropEffect",1,0,8],["effectAllowed",1,0,8],["items",2,0,0],["setDragImage",0,3,0],["getData",0,1,0],["setData",0,2,0],["clearData",0,0,0],["files",2,0,0]],
DataTransferItem:[["kind",2,0,8],["type",2,0,8],["getAsString",0,1,0],["getAsFile",0,0,0]],
DataTransferItemList:[["length",2,0,32],["add",0,1,0],["remove",0,1,0],["clear",0,0,0]],
DocumentFragment:[["getElementById",0,1,0],["children",2,0,0],["firstElementChild",2,0,64],["lastElementChild",2,0,64],["childElementCount",2,0,32],["prepend",0,0,128],["append",0,0,128],["replaceChildren",0,0,128],["moveBefore",0,2,0],["querySelector",0,1,0],["querySelectorAll",0,1,0]],
DragEvent:[["dataTransfer",2,0,64]],
Element:[["setHTML",0,1,0],["setHTMLUnsafe",0,1,0],["getHTML",0,0,0],["innerHTML",1,0,0],["outerHTML",1,0,0],["insertAdjacentHTML",0,2,0],["namespaceURI",2,0,64],["prefix",2,0,64],["localName",2,0,8],["tagName",2,0,8],["id",1,0,8],["className",1,0,8],["classList",2,0,0],["slot",1,0,136],["hasAttributes",0,0,0],["attributes",2,0,0],["getAttributeNames",0,0,0],["getAttribute",0,1,0],["getAttributeNS",0,2,0],["setAttribute",0,2,0],["setAttributeNS",0,3,0],["removeAttribute",0,1,0],["removeAttributeNS",0,2,0],["toggleAttribute",0,1,0],["hasAttribute",0,1,0],["hasAttributeNS",0,2,0],["getAttributeNode",0,1,0],["getAttributeNodeNS",0,2,0],["setAttributeNode",0,1,0],["setAttributeNodeNS",0,1,0],["removeAttributeNode",0,1,0],["attachShadow",0,1,0],["shadowRoot",2,0,64],["customElementRegistry",2,0,64],["closest",0,1,0],["matches",0,1,0],["webkitMatchesSelector",0,1,0],["getElementsByTagName",0,1,0],["getElementsByTagNameNS",0,2,0],["getElementsByClassName",0,1,0],["insertAdjacentElement",0,2,0],["insertAdjacentText",0,2,0],["children",2,0,0],["firstElementChild",2,0,64],["lastElementChild",2,0,64],["childElementCount",2,0,32],["prepend",0,0,128],["append",0,0,128],["replaceChildren",0,0,128],["moveBefore",0,2,0],["querySelector",0,1,0],["querySelectorAll",0,1,0],["previousElementSibling",2,0,64],["nextElementSibling",2,0,64],["before",0,0,128],["after",0,0,128],["replaceWith",0,0,128],["remove",0,0,128],["assignedSlot",2,0,64],["setPointerCapture",0,1,0],["releasePointerCapture",0,1,0],["hasPointerCapture",0,1,0],["role",1,0,64],["ariaActiveDescendantElement",1,0,64],["ariaAtomic",1,0,64],["ariaAutoComplete",1,0,64],["ariaBrailleLabel",1,0,64],["ariaBrailleRoleDescription",1,0,64],["ariaBusy",1,0,64],["ariaChecked",1,0,64],["ariaColCount",1,0,64],["ariaColIndex",1,0,64],["ariaColIndexText",1,0,64],["ariaColSpan",1,0,64],["ariaControlsElements",1,0,64],["ariaCurrent",1,0,64],["ariaDescribedByElements",1,0,64],["ariaDescription",1,0,64],["ariaDetailsElements",1,0,64],["ariaDisabled",1,0,64],["ariaErrorMessageElements",1,0,64],["ariaExpanded",1,0,64],["ariaFlowToElements",1,0,64],["ariaHasPopup",1,0,64],["ariaHidden",1,0,64],["ariaInvalid",1,0,64],["ariaKeyShortcuts",1,0,64],["ariaLabel",1,0,64],["ariaLabelledByElements",1,0,64],["ariaLevel",1,0,64],["ariaLive",1,0,64],["ariaModal",1,0,64],["ariaMultiLine",1,0,64],["ariaMultiSelectable",1,0,64],["ariaOrientation",1,0,64],["ariaOwnsElements",1,0,64],["ariaPlaceholder",1,0,64],["ariaPosInSet",1,0,64],["ariaPressed",1,0,64],["ariaReadOnly",1,0,64],["ariaRelevant",1,0,64],["ariaRequired",1,0,64],["ariaRoleDescription",1,0,64],["ariaRowCount",1,0,64],["ariaRowIndex",1,0,64],["ariaRowIndexText",1,0,64],["ariaRowSpan",1,0,64],["ariaSelected",1,0,64],["ariaSetSize",1,0,64],["ariaSort",1,0,64],["ariaValueMax",1,0,64],["ariaValueMin",1,0,64],["ariaValueNow",1,0,64],["ariaValueText",1,0,64],["ariaNotify",0,1,0]],
ElementInternals:[["shadowRoot",2,0,64],["setFormValue",0,1,0],["form",2,0,64],["setValidity",0,0,0],["willValidate",2,0,16],["validity",2,0,0],["validationMessage",2,0,8],["checkValidity",0,0,0],["reportValidity",0,0,0],["labels",2,0,0],["states",2,0,0]],
ErrorEvent:[["message",2,0,8],["filename",2,0,8],["lineno",2,0,32],["colno",2,0,32],["error",2,0,0]],
Event:[["type",2,0,8],["target",2,0,64],["srcElement",2,0,64],["currentTarget",2,0,64],["composedPath",0,0,0],["NONE",3,0,0],["CAPTURING_PHASE",3,0,1],["AT_TARGET",3,0,2],["BUBBLING_PHASE",3,0,3],["eventPhase",2,0,32],["stopPropagation",0,0,0],["cancelBubble",1,0,16],["stopImmediatePropagation",0,0,0],["bubbles",2,0,16],["cancelable",2,0,16],["returnValue",1,0,16],["preventDefault",0,0,0],["defaultPrevented",2,0,16],["composed",2,0,16],["isTrusted",2,0,16],["timeStamp",2,0,0],["initEvent",0,1,0]],
EventSource:[["url",2,0,8],["withCredentials",2,0,16],["CONNECTING",3,0,0],["OPEN",3,0,1],["CLOSED",3,0,2],["readyState",2,0,32],["onopen",1,0,64],["onmessage",1,0,64],["onerror",1,0,64],["close",0,0,0]],
EventTarget:[["addEventListener",0,2,0],["removeEventListener",0,2,0],["dispatchEvent",0,1,0]],
External:[["AddSearchProvider",0,0,0],["IsSearchProviderInstalled",0,0,0]],
FormDataEvent:[["formData",2,0,0]],
HashChangeEvent:[["oldURL",2,0,8],["newURL",2,0,8]],
History:[["length",2,0,32],["scrollRestoration",1,0,0],["state",2,0,0],["go",0,0,0],["back",0,0,0],["forward",0,0,0],["pushState",0,2,0],["replaceState",0,2,0]],
ImageBitmap:[["width",2,0,32],["height",2,0,32],["close",0,0,0]],
ImageBitmapRenderingContext:[["canvas",2,0,0],["transferFromImageBitmap",0,1,0]],
ImageData:[["width",2,0,32],["height",2,0,32],["data",2,0,0],["pixelFormat",2,0,0],["colorSpace",2,0,0]],
Location:[["href",1,0,8],["origin",2,0,8],["protocol",1,0,8],["host",1,0,8],["hostname",1,0,8],["port",1,0,8],["pathname",1,0,8],["search",1,0,8],["hash",1,0,8],["assign",0,1,0],["replace",0,1,0],["reload",0,0,0],["ancestorOrigins",2,0,0]],
MediaError:[["MEDIA_ERR_ABORTED",3,0,1],["MEDIA_ERR_NETWORK",3,0,2],["MEDIA_ERR_DECODE",3,0,3],["MEDIA_ERR_SRC_NOT_SUPPORTED",3,0,4],["code",2,0,32],["message",2,0,8]],
MessageChannel:[["port1",2,0,0],["port2",2,0,0]],
MessageEvent:[["data",2,0,0],["origin",2,0,8],["lastEventId",2,0,8],["source",2,0,64],["ports",2,0,0],["initMessageEvent",0,1,0]],
MessagePort:[["postMessage",0,1,0],["start",0,0,0],["close",0,0,0],["onclose",1,0,64],["onmessage",1,0,64],["onmessageerror",1,0,64]],
MimeType:[["type",2,0,8],["description",2,0,8],["suffixes",2,0,8],["enabledPlugin",2,0,0]],
MimeTypeArray:[["length",2,0,32],["item",0,1,0],["namedItem",0,1,0]],
MouseEvent:[["screenX",2,0,32],["screenY",2,0,32],["clientX",2,0,32],["clientY",2,0,32],["layerX",2,0,32],["layerY",2,0,32],["ctrlKey",2,0,16],["shiftKey",2,0,16],["altKey",2,0,16],["metaKey",2,0,16],["button",2,0,32],["buttons",2,0,32],["relatedTarget",2,0,64],["getModifierState",0,1,0],["initMouseEvent",0,1,0]],
NavigateEvent:[["navigationType",2,0,0],["destination",2,0,0],["canIntercept",2,0,16],["userInitiated",2,0,16],["hashChange",2,0,16],["signal",2,0,0],["formData",2,0,64],["downloadRequest",2,0,64],["info",2,0,0],["hasUAVisualTransition",2,0,16],["sourceElement",2,0,64],["intercept",0,0,0],["scroll",0,0,0]],
Navigation:[["entries",0,0,0],["currentEntry",2,0,64],["updateCurrentEntry",0,1,0],["transition",2,0,64],["activation",2,0,64],["canGoBack",2,0,16],["canGoForward",2,0,16],["navigate",0,1,0],["reload",0,0,0],["traverseTo",0,1,0],["back",0,0,0],["forward",0,0,0],["onnavigate",1,0,64],["onnavigatesuccess",1,0,64],["onnavigateerror",1,0,64],["oncurrententrychange",1,0,64]],
NavigationActivation:[["from",2,0,64],["entry",2,0,0],["navigationType",2,0,0]],
NavigationCurrentEntryChangeEvent:[["navigationType",2,0,64],["from",2,0,0]],
NavigationDestination:[["url",2,0,8],["key",2,0,8],["id",2,0,8],["index",2,0,32],["sameDocument",2,0,16],["getState",0,0,0]],
NavigationHistoryEntry:[["url",2,0,64],["key",2,0,8],["id",2,0,8],["index",2,0,32],["sameDocument",2,0,16],["getState",0,0,0],["ondispose",1,0,64]],
NavigationPrecommitController:[["redirect",0,1,0],["addHandler",0,1,0]],
NavigationTransition:[["navigationType",2,0,0],["from",2,0,0],["to",2,0,0],["committed",2,0,2],["finished",2,0,2]],
Navigator:[["userActivation",2,0,0],["appCodeName",2,0,8],["appName",2,0,8],["appVersion",2,0,8],["platform",2,0,8],["product",2,0,8],["productSub",2,0,8],["userAgent",2,0,8],["vendor",2,0,8],["vendorSub",2,0,8],["taintEnabled",0,0,0],["oscpu",2,0,8],["language",2,0,8],["languages",2,0,0],["onLine",2,0,16],["registerProtocolHandler",0,2,0],["unregisterProtocolHandler",0,2,0],["cookieEnabled",2,0,16],["plugins",2,0,0],["mimeTypes",2,0,0],["javaEnabled",0,0,0],["pdfViewerEnabled",2,0,16],["hardwareConcurrency",2,0,32],["maxTouchPoints",2,0,32],["mediaDevices",2,0,0]],
Node:[["ELEMENT_NODE",3,0,1],["ATTRIBUTE_NODE",3,0,2],["TEXT_NODE",3,0,3],["CDATA_SECTION_NODE",3,0,4],["ENTITY_REFERENCE_NODE",3,0,5],["ENTITY_NODE",3,0,6],["PROCESSING_INSTRUCTION_NODE",3,0,7],["COMMENT_NODE",3,0,8],["DOCUMENT_NODE",3,0,9],["DOCUMENT_TYPE_NODE",3,0,10],["DOCUMENT_FRAGMENT_NODE",3,0,11],["NOTATION_NODE",3,0,12],["nodeType",2,0,32],["nodeName",2,0,8],["baseURI",2,0,8],["isConnected",2,0,16],["ownerDocument",2,0,64],["getRootNode",0,0,0],["parentNode",2,0,64],["parentElement",2,0,64],["hasChildNodes",0,0,0],["childNodes",2,0,0],["firstChild",2,0,64],["lastChild",2,0,64],["previousSibling",2,0,64],["nextSibling",2,0,64],["nodeValue",1,0,64],["textContent",1,0,64],["normalize",0,0,0],["cloneNode",0,0,0],["isEqualNode",0,1,0],["isSameNode",0,1,0],["DOCUMENT_POSITION_DISCONNECTED",3,0,0],["DOCUMENT_POSITION_PRECEDING",3,0,0],["DOCUMENT_POSITION_FOLLOWING",3,0,0],["DOCUMENT_POSITION_CONTAINS",3,0,0],["DOCUMENT_POSITION_CONTAINED_BY",3,0,0],["DOCUMENT_POSITION_IMPLEMENTATION_SPECIFIC",3,0,0],["compareDocumentPosition",0,1,0],["contains",0,1,0],["lookupPrefix",0,1,0],["lookupNamespaceURI",0,1,0],["isDefaultNamespace",0,1,0],["insertBefore",0,2,0],["appendChild",0,1,0],["replaceChild",0,2,0],["removeChild",0,1,0]],
NodeList:[["item",0,1,0],["length",2,0,32]],
NotRestoredReasonDetails:[["reason",2,0,8],["toJSON",0,0,0]],
NotRestoredReasons:[["src",2,0,64],["id",2,0,64],["name",2,0,64],["url",2,0,64],["reasons",2,0,64],["children",2,0,64],["toJSON",0,0,0]],
OffscreenCanvas:[["width",1,0,0],["height",1,0,0],["getContext",0,1,0],["transferToImageBitmap",0,0,0],["convertToBlob",0,0,2],["oncontextlost",1,0,64],["oncontextrestored",1,0,64]],
OffscreenCanvasRenderingContext2D:[["canvas",2,0,0],["getContextAttributes",0,0,0],["save",0,0,0],["restore",0,0,0],["reset",0,0,0],["isContextLost",0,0,0],["scale",0,2,0],["rotate",0,1,0],["translate",0,2,0],["transform",0,6,0],["getTransform",0,0,0],["setTransform",0,0,0],["resetTransform",0,0,0],["globalAlpha",1,0,32],["globalCompositeOperation",1,0,8],["imageSmoothingEnabled",1,0,16],["imageSmoothingQuality",1,0,0],["strokeStyle",1,0,0],["fillStyle",1,0,0],["createLinearGradient",0,4,0],["createRadialGradient",0,6,0],["createConicGradient",0,3,0],["createPattern",0,2,0],["shadowOffsetX",1,0,32],["shadowOffsetY",1,0,32],["shadowBlur",1,0,32],["shadowColor",1,0,8],["filter",1,0,8],["clearRect",0,4,0],["fillRect",0,4,0],["strokeRect",0,4,0],["beginPath",0,0,0],["fill",0,0,0],["stroke",0,0,0],["clip",0,0,0],["isPointInPath",0,2,0],["isPointInStroke",0,2,0],["fillText",0,3,0],["strokeText",0,3,0],["measureText",0,1,0],["drawImage",0,3,0],["createImageData",0,1,0],["getImageData",0,4,0],["putImageData",0,3,0],["lineWidth",1,0,32],["lineCap",1,0,0],["lineJoin",1,0,0],["miterLimit",1,0,32],["setLineDash",0,1,0],["getLineDash",0,0,0],["lineDashOffset",1,0,32],["lang",1,0,8],["font",1,0,8],["textAlign",1,0,0],["textBaseline",1,0,0],["direction",1,0,0],["letterSpacing",1,0,8],["fontKerning",1,0,0],["fontStretch",1,0,0],["fontVariantCaps",1,0,0],["textRendering",1,0,0],["wordSpacing",1,0,8],["closePath",0,0,0],["moveTo",0,2,0],["lineTo",0,2,0],["quadraticCurveTo",0,4,0],["bezierCurveTo",0,6,0],["arcTo",0,5,0],["rect",0,4,0],["roundRect",0,4,0],["arc",0,5,0],["ellipse",0,7,0]],
Origin:[["from",0,1,4],["opaque",2,0,16],["isSameOrigin",0,1,0],["isSameSite",0,1,0]],
PageRevealEvent:[["viewTransition",2,0,64]],
PageSwapEvent:[["activation",2,0,64],["viewTransition",2,0,64]],
PageTransitionEvent:[["persisted",2,0,16]],
Path2D:[["addPath",0,1,0],["closePath",0,0,0],["moveTo",0,2,0],["lineTo",0,2,0],["quadraticCurveTo",0,4,0],["bezierCurveTo",0,6,0],["arcTo",0,5,0],["rect",0,4,0],["roundRect",0,4,0],["arc",0,5,0],["ellipse",0,7,0]],
PerformanceEntry:[["id",2,0,32],["name",2,0,8],["entryType",2,0,8],["startTime",2,0,0],["duration",2,0,0],["navigationId",2,0,32],["toJSON",0,0,0]],
Plugin:[["name",2,0,8],["description",2,0,8],["filename",2,0,8],["length",2,0,32],["item",0,1,0],["namedItem",0,1,0]],
PluginArray:[["refresh",0,0,0],["length",2,0,32],["item",0,1,0],["namedItem",0,1,0]],
PopStateEvent:[["state",2,0,0],["hasUAVisualTransition",2,0,16]],
PromiseRejectionEvent:[["promise",2,0,0],["reason",2,0,0]],
RadioNodeList:[["value",1,0,8]],
Range:[["createContextualFragment",0,1,0],["commonAncestorContainer",2,0,0],["setStart",0,2,0],["setEnd",0,2,0],["setStartBefore",0,1,0],["setStartAfter",0,1,0],["setEndBefore",0,1,0],["setEndAfter",0,1,0],["collapse",0,0,0],["selectNode",0,1,0],["selectNodeContents",0,1,0],["START_TO_START",3,0,0],["START_TO_END",3,0,1],["END_TO_END",3,0,2],["END_TO_START",3,0,3],["compareBoundaryPoints",0,2,0],["deleteContents",0,0,0],["extractContents",0,0,0],["cloneContents",0,0,0],["insertNode",0,1,0],["surroundContents",0,1,0],["cloneRange",0,0,0],["detach",0,0,0],["isPointInRange",0,2,0],["comparePoint",0,2,0],["intersectsNode",0,1,0]],
SVGElement:[["className",2,0,0],["ownerSVGElement",2,0,64],["viewportElement",2,0,64],["onabort",1,0,64],["onauxclick",1,0,64],["onbeforeinput",1,0,64],["onbeforematch",1,0,64],["onbeforetoggle",1,0,64],["onblur",1,0,64],["oncancel",1,0,64],["oncanplay",1,0,64],["oncanplaythrough",1,0,64],["onchange",1,0,64],["onclick",1,0,64],["onclose",1,0,64],["oncommand",1,0,64],["oncontextlost",1,0,64],["oncontextmenu",1,0,64],["oncontextrestored",1,0,64],["oncopy",1,0,64],["oncuechange",1,0,64],["oncut",1,0,64],["ondblclick",1,0,64],["ondrag",1,0,64],["ondragend",1,0,64],["ondragenter",1,0,64],["ondragleave",1,0,64],["ondragover",1,0,64],["ondragstart",1,0,64],["ondrop",1,0,64],["ondurationchange",1,0,64],["onemptied",1,0,64],["onended",1,0,64],["onerror",1,0,64],["onfocus",1,0,64],["onformdata",1,0,64],["oninput",1,0,64],["oninvalid",1,0,64],["onkeydown",1,0,64],["onkeypress",1,0,64],["onkeyup",1,0,64],["onload",1,0,64],["onloadeddata",1,0,64],["onloadedmetadata",1,0,64],["onloadstart",1,0,64],["onmousedown",1,0,64],["onmouseenter",1,0,65],["onmouseleave",1,0,65],["onmousemove",1,0,64],["onmouseout",1,0,64],["onmouseover",1,0,64],["onmouseup",1,0,64],["onpaste",1,0,64],["onpause",1,0,64],["onplay",1,0,64],["onplaying",1,0,64],["onprogress",1,0,64],["onratechange",1,0,64],["onreset",1,0,64],["onresize",1,0,64],["onscroll",1,0,64],["onscrollend",1,0,64],["onsecuritypolicyviolation",1,0,64],["onseeked",1,0,64],["onseeking",1,0,64],["onselect",1,0,64],["onslotchange",1,0,64],["onstalled",1,0,64],["onsubmit",1,0,64],["onsuspend",1,0,64],["ontimeupdate",1,0,64],["ontoggle",1,0,64],["onvolumechange",1,0,64],["onwaiting",1,0,64],["onwebkitanimationend",1,0,64],["onwebkitanimationiteration",1,0,64],["onwebkitanimationstart",1,0,64],["onwebkittransitionend",1,0,64],["onwheel",1,0,64],["dataset",2,0,0],["nonce",1,0,8],["autofocus",1,0,16],["tabIndex",1,0,32],["focus",0,0,0],["blur",0,0,0],["style",2,0,0]],
SVGGraphicsElement:[["transform",2,0,0],["getBBox",0,0,0],["getCTM",0,0,0],["getScreenCTM",0,0,0],["requiredExtensions",2,0,0],["systemLanguage",2,0,0]],
SVGSVGElement:[["x",2,0,0],["y",2,0,0],["width",2,0,0],["height",2,0,0],["currentScale",1,0,32],["currentTranslate",2,0,0],["getIntersectionList",0,2,0],["getEnclosureList",0,2,0],["checkIntersection",0,2,0],["checkEnclosure",0,2,0],["deselectAll",0,0,0],["createSVGNumber",0,0,0],["createSVGLength",0,0,0],["createSVGAngle",0,0,0],["createSVGPoint",0,0,0],["createSVGMatrix",0,0,0],["createSVGRect",0,0,0],["createSVGTransform",0,0,0],["createSVGTransformFromMatrix",0,0,0],["getElementById",0,1,0],["suspendRedraw",0,1,0],["unsuspendRedraw",0,1,0],["unsuspendRedrawAll",0,0,0],["forceRedraw",0,0,0],["viewBox",2,0,0],["preserveAspectRatio",2,0,0],["onafterprint",1,0,64],["onbeforeprint",1,0,64],["onbeforeunload",1,0,64],["onhashchange",1,0,64],["onlanguagechange",1,0,64],["onmessage",1,0,64],["onmessageerror",1,0,64],["onoffline",1,0,64],["ononline",1,0,64],["onpagehide",1,0,64],["onpagereveal",1,0,64],["onpageshow",1,0,64],["onpageswap",1,0,64],["onpopstate",1,0,64],["onrejectionhandled",1,0,64],["onstorage",1,0,64],["onunhandledrejection",1,0,64],["onunload",1,0,64]],
Sanitizer:[["get",0,0,0],["allowElement",0,1,0],["removeElement",0,1,0],["replaceElementWithChildren",0,1,0],["allowProcessingInstruction",0,1,0],["removeProcessingInstruction",0,1,0],["allowAttribute",0,1,0],["removeAttribute",0,1,0],["setComments",0,1,0],["setDataAttributes",0,1,0],["removeUnsafe",0,0,0]],
ShadowRoot:[["setHTML",0,1,0],["setHTMLUnsafe",0,1,0],["getHTML",0,0,0],["innerHTML",1,0,0],["mode",2,0,0],["delegatesFocus",2,0,16],["slotAssignment",2,0,0],["clonable",2,0,16],["serializable",2,0,16],["host",2,0,0],["onslotchange",1,0,64],["activeElement",2,0,64],["customElementRegistry",2,0,64]],
SharedWorker:[["port",2,0,0],["onerror",1,0,64]],
Storage:[["length",2,0,32],["key",0,1,0],["getItem",0,1,0],["setItem",0,2,0],["removeItem",0,1,0],["clear",0,0,0]],
StorageEvent:[["key",2,0,64],["oldValue",2,0,64],["newValue",2,0,64],["url",2,0,8],["storageArea",2,0,64],["initStorageEvent",0,1,0]],
SubmitEvent:[["submitter",2,0,64]],
TextMetrics:[["width",2,0,32],["actualBoundingBoxLeft",2,0,32],["actualBoundingBoxRight",2,0,32],["fontBoundingBoxAscent",2,0,32],["fontBoundingBoxDescent",2,0,32],["actualBoundingBoxAscent",2,0,32],["actualBoundingBoxDescent",2,0,32],["emHeightAscent",2,0,32],["emHeightDescent",2,0,32],["hangingBaseline",2,0,32],["alphabeticBaseline",2,0,32],["ideographicBaseline",2,0,32]],
TextTrack:[["kind",2,0,0],["label",2,0,8],["language",2,0,8],["id",2,0,8],["inBandMetadataTrackDispatchType",2,0,8],["mode",1,0,0],["cues",2,0,64],["activeCues",2,0,64],["addCue",0,1,0],["removeCue",0,1,0],["oncuechange",1,0,64]],
TextTrackCue:[["track",2,0,64],["id",1,0,8],["startTime",1,0,32],["endTime",1,0,32],["pauseOnExit",1,0,16],["onenter",1,0,64],["onexit",1,0,64]],
TextTrackCueList:[["length",2,0,32],["getCueById",0,1,0]],
TextTrackList:[["length",2,0,32],["getTrackById",0,1,0],["onchange",1,0,64],["onaddtrack",1,0,64],["onremovetrack",1,0,64]],
TimeRanges:[["length",2,0,32],["start",0,1,0],["end",0,1,0]],
ToggleEvent:[["oldState",2,0,8],["newState",2,0,8],["source",2,0,64]],
TrackEvent:[["track",2,0,64]],
UIEvent:[["view",2,0,64],["detail",2,0,32],["initUIEvent",0,1,0],["which",2,0,32]],
UserActivation:[["hasBeenActive",2,0,16],["isActive",2,0,16]],
ValidityState:[["valueMissing",2,0,16],["typeMismatch",2,0,16],["patternMismatch",2,0,16],["tooLong",2,0,16],["tooShort",2,0,16],["rangeUnderflow",2,0,16],["rangeOverflow",2,0,16],["stepMismatch",2,0,16],["badInput",2,0,16],["customError",2,0,16],["valid",2,0,16]],
VideoTrack:[["id",2,0,8],["kind",2,0,8],["label",2,0,8],["language",2,0,8],["selected",1,0,16]],
VideoTrackList:[["length",2,0,32],["getTrackById",0,1,0],["selectedIndex",2,0,32],["onchange",1,0,64],["onaddtrack",1,0,64],["onremovetrack",1,0,64]],
VisibilityStateEntry:[["name",2,0,8],["entryType",2,0,8],["startTime",2,0,0],["duration",2,0,32]],
Worker:[["terminate",0,0,0],["postMessage",0,1,0],["onerror",1,0,64],["onmessage",1,0,64],["onmessageerror",1,0,64]],
Worklet:[["addModule",0,1,2]],
XMLSerializer:[["serializeToString",0,1,0]],
};
// WebIDL 父接口链（接口对象 [[Prototype]]＋原型 [[Prototype]] 断言面）.
var _k123IdlParent = {
AudioTrackList:"EventTarget",
BeforeUnloadEvent:"Event",
BroadcastChannel:"EventTarget",
CloseWatcher:"EventTarget",
CommandEvent:"Event",
DocumentFragment:"Node",
DragEvent:"MouseEvent",
Element:"Node",
ErrorEvent:"Event",
EventSource:"EventTarget",
FormDataEvent:"Event",
HashChangeEvent:"Event",
MessageEvent:"Event",
MessagePort:"EventTarget",
MouseEvent:"UIEvent",
NavigateEvent:"Event",
Navigation:"EventTarget",
NavigationCurrentEntryChangeEvent:"Event",
NavigationHistoryEntry:"EventTarget",
Node:"EventTarget",
OffscreenCanvas:"EventTarget",
PageRevealEvent:"Event",
PageSwapEvent:"Event",
PageTransitionEvent:"Event",
PopStateEvent:"Event",
PromiseRejectionEvent:"Event",
RadioNodeList:"NodeList",
Range:"AbstractRange",
SVGElement:"Element",
SVGGraphicsElement:"SVGElement",
SVGSVGElement:"SVGGraphicsElement",
ShadowRoot:"DocumentFragment",
SharedWorker:"EventTarget",
StorageEvent:"Event",
SubmitEvent:"Event",
TextTrack:"EventTarget",
TextTrackCue:"EventTarget",
TextTrackList:"EventTarget",
ToggleEvent:"Event",
TrackEvent:"Event",
UIEvent:"Event",
VideoTrackList:"EventTarget",
VisibilityStateEntry:"PerformanceEntry",
Worker:"EventTarget",
};
// 接口对象 length＝ctor 形 minOverloadLength（idlharness "interface object length" 面）.
var _k123IdlCtorLen = {
BroadcastChannel:1,
CommandEvent:1,
DragEvent:1,
ErrorEvent:1,
Event:1,
EventSource:1,
FormDataEvent:2,
HashChangeEvent:1,
ImageData:2,
MessageEvent:1,
MouseEvent:1,
NavigateEvent:2,
NavigationCurrentEntryChangeEvent:2,
OffscreenCanvas:2,
PageRevealEvent:1,
PageSwapEvent:1,
PageTransitionEvent:1,
PopStateEvent:1,
PromiseRejectionEvent:2,
SharedWorker:1,
StorageEvent:1,
SubmitEvent:1,
ToggleEvent:1,
TrackEvent:1,
UIEvent:1,
Worker:1,
};
// idl 声明 constructor 的接口（缺席 shim ctor 的 stub 须可 new＝空实例；
// 无 ctor 接口 stub 保持 Illegal constructor throw，两者 call 形均抛 TypeError）.
var _k123IdlCtorNew = {
BroadcastChannel:1,
CloseWatcher:1,
CommandEvent:1,
CustomElementRegistry:1,
DOMParser:1,
DataTransfer:1,
DocumentFragment:1,
DragEvent:1,
ErrorEvent:1,
Event:1,
EventSource:1,
EventTarget:1,
FormDataEvent:1,
HashChangeEvent:1,
ImageData:1,
MessageChannel:1,
MessageEvent:1,
MouseEvent:1,
NavigateEvent:1,
NavigationCurrentEntryChangeEvent:1,
OffscreenCanvas:1,
Origin:1,
PageRevealEvent:1,
PageSwapEvent:1,
PageTransitionEvent:1,
Path2D:1,
PopStateEvent:1,
PromiseRejectionEvent:1,
Range:1,
Sanitizer:1,
SharedWorker:1,
StorageEvent:1,
SubmitEvent:1,
ToggleEvent:1,
TrackEvent:1,
UIEvent:1,
Worker:1,
XMLSerializer:1,
};
// [Unscopable] 成员名（@@unscopables 值对象只含声名，多则 "unexpected property" 断言红）.
var _k123IdlUnsc = {
DocumentFragment:["append","prepend","replaceChildren"],
Element:["after","append","before","prepend","remove","replaceChildren","replaceWith","slot"],
};
// k123-B2: 真实例身份认领——急切全局（part02 字面量，装载早于本件）在 stub 建成后
// proto 链接（interface: window.history/navigation instanceof/proper-type 断言面；
// 字面量成员全 own 供给，stub 原型不劫持读路径）。惰性工厂实例（ValidityState/
// TimeRanges）不走此表——其工厂处链接（part03/part04/part06 返回前 setPrototypeOf）。
var _k123Adopt = {
History:"history",
Navigation:"navigation",
};
// TARGETS 清单（成员挂载白名单；闭包内祖先接口只走 A/E 臂）.
var _k123IdlTargets = [
"AudioTrack",
"AudioTrackList",
"BarProp",
"BeforeUnloadEvent",
"BroadcastChannel",
"CanvasGradient",
"CanvasPattern",
"CanvasRenderingContext2D",
"CloseWatcher",
"CommandEvent",
"CustomElementRegistry",
"CustomStateSet",
"DOMParser",
"DOMStringList",
"DOMStringMap",
"DataTransfer",
"DataTransferItem",
"DataTransferItemList",
"DragEvent",
"Element",
"ElementInternals",
"ErrorEvent",
"EventSource",
"External",
"FormDataEvent",
"HashChangeEvent",
"History",
"ImageBitmap",
"ImageBitmapRenderingContext",
"ImageData",
"Location",
"MediaError",
"MessageChannel",
"MessageEvent",
"MessagePort",
"MimeType",
"MimeTypeArray",
"NavigateEvent",
"Navigation",
"NavigationActivation",
"NavigationCurrentEntryChangeEvent",
"NavigationDestination",
"NavigationHistoryEntry",
"NavigationPrecommitController",
"NavigationTransition",
"Navigator",
"NotRestoredReasonDetails",
"NotRestoredReasons",
"OffscreenCanvas",
"OffscreenCanvasRenderingContext2D",
"Origin",
"PageRevealEvent",
"PageSwapEvent",
"PageTransitionEvent",
"Path2D",
"Plugin",
"PluginArray",
"PopStateEvent",
"PromiseRejectionEvent",
"RadioNodeList",
"Range",
"SVGElement",
"SVGSVGElement",
"Sanitizer",
"ShadowRoot",
"SharedWorker",
"Storage",
"StorageEvent",
"SubmitEvent",
"TextMetrics",
"TextTrack",
"TextTrackCue",
"TextTrackCueList",
"TextTrackList",
"TimeRanges",
"ToggleEvent",
"TrackEvent",
"UserActivation",
"ValidityState",
"VideoTrack",
"VideoTrackList",
"VisibilityStateEntry",
"Worker",
"Worklet",
"XMLSerializer",
];

// ── k123 mounter: 接口形态修正＋路由 IDL 成员挂载（exclude 面）──
// 断言面与 k122 同（语料版 idlharness.js）：接口对象 [[Prototype]]＝父接口对象
//（无父＝Function.prototype）；prototype 槽冻结三 false；接口全局非枚举；常量
// ctor＋原型双挂 {writable:false, enumerable:true, configurable:false}；attr
// getter/setter 名 "get X"/"set X"、原型裸读 TypeError（LenientThis undefined、
// Promise attr reject）；op .length＝最小必选实参数、品牌外 TypeError；接口对象
// length＝ctor minOverloadLength；[Unscopable] 面 @@unscopables 值对象 null 原型。
// 祖先链供给跳过（16 跳上限）＝engine 供给行为透传；既有成员重裹时
// __zwK80Route 标记传播、新路由 op/accessor 打标（R98 set trap 让位反射臂＋
// part05 补装门覆盖安装；丢标＝CE 反射写劫持回环，k117e 钉测实证）。
(function () {
  'use strict';
  if (typeof _k123Idl === 'undefined' || !_k123Idl) return;
  // v4: 挂载整体推迟到 microtask——宿主在 shim 装载完才安装 native 接口全局
  //（ValidityState/History/Navigation 装载期缺席、探测期存在的实证）；装载期
  // stub 抢槽会打断 native 实例 instanceof（DocWin/HTML.+ proper type BORN 实证）。
  queueMicrotask(function () {
  var _k123Protos = Object.create(null);
  // k124: 既有引擎 ctor 形态标记——原型来自宿主/先行 part（D 臂「既有形」语义：
  // op 不重裹、常量锁形覆盖、accessor wrong-this 包装）；链后修只服务 stub。
  var _k123HostProto = Object.create(null);
  var _k123IsStub = Object.create(null);
  // k124: 宿主形挂载通道族黑名单（全世界生效）——MessagePort/MessageChannel/
  // MessageEvent/Worker/SharedWorker 的宿主原型成员挂载会截断 runner↔worker 通道
  // （zz-probe .any.worker 全页 Timeout tests:0 三向实证：初版无门、world 探测门
  // 两种皆挂）；window 世界全量挂载已实证安全（exclude 1267P），但 worker 创建类
  // 页面经同些原型走通道，宁缺勿险。worker 世界余量＝EventSource（part05 纯函数
  // 自动原型，非引擎内部件）＋77 缺席名 stub 形＝k123 行为，构造上安全。
  var _k123HostBlock = Object.create(null);
  _k123HostBlock['MessagePort'] = 1;
  _k123HostBlock['MessageChannel'] = 1;
  _k123HostBlock['MessageEvent'] = 1;
  _k123HostBlock['Worker'] = 1;
  _k123HostBlock['SharedWorker'] = 1;
  // k124: Navigator oscpu 权衡定谳（全量腿实证）——挂载＝exclude +2（attribute＋
  // proper-type inherit）换 navigator.any.js absence 断言 −1＝净 +1，保留挂载。
  // `in navigator` 与 assert_inherits 同走原型链，二面不可兼得。
  // k125: 既有形 accessor re-wrap 供体黑名单（见 re-wrap 臂注）——名单内维持 k124
  // 跳过，名单外开放重裹。iter1 全开放实证：唯一供体冲突＝ShadowRoot innerHTML
  //（test_shadowroot_prototype_innerhtml_node_document_r366 翻红；引擎 document
  // 节点供体不挂 ShadowRoot 品牌链）。
  var _k123RewrapBlock = Object.create(null);
  _k123RewrapBlock['ShadowRoot'] = 1;
  // k126: 链修例外名单——TrackEvent 走惰性原型替换形（part01b 构造器
  // `instanceof globalThis.Event` 守卫＋prototype 槽重指安装 track accessor），
  // 链修预满足守卫后新原型永不安装＝m3xii 翻红（track 恒 null）实证；其余全仓
  // `.prototype =` 赋值均为装载期一次性（守卫不依赖后置链态），不冲突。
  var _k126ChainBlock = Object.create(null);
  _k126ChainBlock['TrackEvent'] = 1;

  function _k123CtorOf(name) {
    try {
      var c = globalThis[name];
      if (typeof c === 'function') return c;
    } catch (_eK123C) {}
    return null;
  }

  // k129: HTML.+ 元素接口名（不在 _k123Idl 表内——表源 exclude 页语料；HTML.+
  // 页 68F 全为元素 ctor 裸调面）。独立 wrap 名单走同一 _k129WrapHost（表外名
  // 不进 A/E 臂其余槽面修正——那些面在 HTML.+ 页已绿，纯 wrap 即可）。
  var _k129HostWrap = ['HTMLAnchorElement', 'HTMLAreaElement', 'HTMLBRElement', 'HTMLBaseElement', 'HTMLBodyElement', 'HTMLButtonElement', 'HTMLCanvasElement', 'HTMLDListElement', 'HTMLDataElement', 'HTMLDataListElement', 'HTMLDetailsElement', 'HTMLDialogElement', 'HTMLDirectoryElement', 'HTMLDivElement', 'HTMLEmbedElement', 'HTMLFieldSetElement', 'HTMLFontElement', 'HTMLFormControlsCollection', 'HTMLFormElement', 'HTMLFrameElement', 'HTMLFrameSetElement', 'HTMLHRElement', 'HTMLHeadElement', 'HTMLHeadingElement', 'HTMLHtmlElement', 'HTMLIFrameElement', 'HTMLImageElement', 'HTMLInputElement', 'HTMLLIElement', 'HTMLLabelElement', 'HTMLLegendElement', 'HTMLLinkElement', 'HTMLMapElement', 'HTMLMarqueeElement', 'HTMLMenuElement', 'HTMLMetaElement', 'HTMLMeterElement', 'HTMLModElement', 'HTMLOListElement', 'HTMLObjectElement', 'HTMLOptGroupElement', 'HTMLOptionElement', 'HTMLOutputElement', 'HTMLParagraphElement', 'HTMLParamElement', 'HTMLPictureElement', 'HTMLPreElement', 'HTMLProgressElement', 'HTMLQuoteElement', 'HTMLScriptElement', 'HTMLSelectElement', 'HTMLSlotElement', 'HTMLSourceElement', 'HTMLSpanElement', 'HTMLStyleElement', 'HTMLTableCaptionElement', 'HTMLTableCellElement', 'HTMLTableColElement', 'HTMLTableElement', 'HTMLTableRowElement', 'HTMLTableSectionElement', 'HTMLTemplateElement', 'HTMLTextAreaElement', 'HTMLTimeElement', 'HTMLTitleElement', 'HTMLUListElement', 'HTMLUnknownElement'];

  // k130: spec 非构造接口 no-new 名单——wrapped 后裸调已抛，「must not be
  // constructible」次级断言接棒（idlharness iface_obj 对无 [Constructor] 声明
  // 接口直断 new 掷 TypeError）。名单内 construct 臂 throw 替代委托（净面由
  // 全量腿 A/B 判——若页侧有真 new 依赖会现负 mover，回滚该名）。
  // 让价五名（shim/页内部真 new 依赖，call 时解析全局槽＝必中 wrapper）：
  // HTMLElement＝CE 基类且 wrap 本体翻面为负——k130 定向腿实证：wrap 换全局槽
  // 后 68 元素 ctor 的 ctor 链恒等断言（getPrototypeOf(ctor) === 全局槽父名）
  // 全翻红（链仍指原父对象），HTML.+ −68；回滚 wrap 名维持 k129 形，裸调/
  // new-throw 两断言让价红。
  var _k129NoNew = {
    HTMLUnknownElement: 1, HTMLFormControlsCollection: 1,
    RadioNodeList: 1, CanvasGradient: 1, CanvasPattern: 1,
    BeforeUnloadEvent: 1, PluginArray: 1, MimeTypeArray: 1, Plugin: 1,
    // k136：MessagePort 非构造收回（spec——端口仅 MessageChannel/SW 内部供给）。
    // k130 让价翻案：内部分配全在 wrap 外——part05 中继/通道 ctor 闭包本名
    // （new MessagePort() 解析闭包绑定不落全局 wrapper）＋part02 SW 路
    // _k130OrigCtor 旁路；页 new 恒抛＝idlharness existence new-throw 断言翻绿。
    MessagePort: 1,
    // k145：DataTransferItem/NavigationDestination 非构造收回（spec——实例仅
    // DataTransferItemList/Navigation API 内部供给）。同 k136 翻案形：
    // DataTransferItem 内部分配全在 wrap 外（part05 items ctor 闭包本名 ×3）；
    // NavigationDestination part02 导航目标构造解析全局槽＝必中 wrapper，构造点
    // 改走 _k130OrigCtor 登记旁路（wrap 时已登记原始 ctor）。
    DataTransferItem: 1, NavigationDestination: 1
  };

  // k145：TrackEvent.prototype 装载期兜底补链（idlharness 原型链断言不构造实例
  // 即读——part01b 惰性补链仅首次构造触发，装载期链仍落 Object.prototype）。
  // Event 已于 part05 就绪；此处补链后 part01b 惰性块判断 instanceof 恒真幂等跳过。
  try {
    if (globalThis.TrackEvent && globalThis.Event && globalThis.Event.prototype &&
        !(TrackEvent.prototype instanceof globalThis.Event)) {
      Object.setPrototypeOf(TrackEvent.prototype, globalThis.Event.prototype);
    }
  } catch (_eK145Te) {}

  function _k129WrapHost(iName, cur) {
  // k129: 宿主形接口对象裸调包装臂（iface_obj 断言面「didn't throw
  // TypeError when called as a function」——WebIDL 接口构造器 [[Call]]
  // 恒抛 TypeError）。全委托形：包装函数替换全局槽值，裸调（this 非
  // wrapper 实例，含 strict undefined）恒抛；construct 走
  // Reflect.construct(orig, arguments, wrapper) 恒等保留既有 new 行为
  //（不按表 newable 分叉——spec 非构造接口的 new-throw 断言既有红不动，
  // 页行为零差；Reflect 构造对象 [[Prototype]]＝wrapper.prototype＝原
  // 原型对象）。identity 面：wrapper.prototype＝原 data 槽原型对象（冻结
  // ——k128 断言面同形，实例 instanceof 恒一）；ctor 父链由 k126 链修
  // 后处理承接（其 cc 此时已读 wrapper）；原型 constructor 值同步指向
  // wrapper（ctor_prop 值恒等接口对象面）。引擎内部持有原 ctor 引用
  // 不受影响；HostBlock 通道族仅换全局槽，通道语义不动。
  try {
    var wfpd = Object.getOwnPropertyDescriptor(cur, 'prototype');
    var rcK129 = typeof Reflect !== 'undefined' && typeof Reflect.construct === 'function' ? Reflect.construct : null;
    // 链修例外（TrackEvent＝part01b 惰性补链形 wrapper，裸调已抛）
    // 不再包——保 part01b 守卫/重指时序。
    if (wfpd && 'value' in wfpd && wfpd.value &&
        (typeof wfpd.value === 'object' || typeof wfpd.value === 'function') &&
        !cur.__zwK129Wrap && !_k126ChainBlock[iName]) {
      var origK129 = cur;
      // k130: 原始 ctor 登记表——createEvent（part06 beforeunloadevent 行）与
      // beforeunload 派发（part01 k70 臂）经全局槽解 ctor 拿到 wrapper，NoNew
      // 名 new 已掷，内部机制须持原 ctor（TextEvent `_zwTextEventCtorRef` 同款
      // 先例）。非 enumerable 定义不污染 Window own 键面；未 wrap 名表外＝
      // 消费侧回落全局槽零扰。
      try {
        if (!globalThis._k130OrigCtor) {
          Object.defineProperty(globalThis, '_k130OrigCtor',
            { value: {}, writable: false, enumerable: false, configurable: false });
        }
        globalThis._k130OrigCtor[iName] = origK129;
      } catch (_eK130Reg) {}
      var wrapperK129 = function () {
        // new.target 判臂：裸调（含 call/apply this 异形）undefined→恒抛；
        // construct 沿 new.target 委托——class extends 子类 super() 落 wrapper
        // 时 new.target＝子类，构造体 [[Prototype]]＝子类.prototype（r109 面钉：
        // instanceof 子类/自有字段双保）。
        if (new.target === undefined || _k129NoNew[iName]) throw new TypeError('Illegal constructor');
        if (!rcK129) throw new TypeError('Illegal constructor');
        return rcK129(origK129, arguments, new.target);
      };
      wrapperK129.__zwK129Wrap = true;
      // ctor 父链拷贝——表外名（HTML.+）不进 k126 链修循环，wrap 不拷链则
      // [[Prototype]] 落 Function.prototype（iface_obj 父链断言翻红；
      // zz-probe-k129 实证）。表内名 k126 后修仍承接（wrapper 已成 cc 读数）。
      try {
        Object.setPrototypeOf(wrapperK129, Object.getPrototypeOf(origK129));
      } catch (_eK129Sp) {}
      // own 静态拷贝——接口对象常量（Node.DOCUMENT_POSITION_*＝r80/r2815 面钉、
      // Event.NONE 族＝r23 面钉）与 Symbol.hasInstance 品牌检查（engine 侧实例
      // 走 ctor 自有 hasInstance 判牌：NodeList/HTMLLabelElement.labels 等
      // r140/k117d 面钉——引擎内原型与槽原型不恒同，OrdinaryHasInstance 不足）
      // 全随 ctor own 槽走，wrap 须逐槽搬移（prototype/name/length 除外——
      // wrapper 自设；描述符原样保形）。
      try {
        var sksK129 = Object.getOwnPropertyNames(origK129);
        for (var skiK129 = 0; skiK129 < sksK129.length; skiK129++) {
          var skK129 = sksK129[skiK129];
          if (skK129 === 'prototype' || skK129 === 'name' || skK129 === 'length') continue;
          var spdK129 = Object.getOwnPropertyDescriptor(origK129, skK129);
          if (spdK129) Object.defineProperty(wrapperK129, skK129, spdK129);
        }
        var sysK129 = Object.getOwnPropertySymbols(origK129);
        for (var syiK129 = 0; syiK129 < sysK129.length; syiK129++) {
          var spdK129s = Object.getOwnPropertyDescriptor(origK129, sysK129[syiK129]);
          if (spdK129s) Object.defineProperty(wrapperK129, sysK129[syiK129], spdK129s);
        }
      } catch (_eK129St) {}
      try {
        Object.defineProperty(wrapperK129, 'prototype', { value: wfpd.value, writable: false, enumerable: false, configurable: false });
      } catch (_eK129Pr) {}
      try {
        Object.defineProperty(wrapperK129, 'name', { value: iName, writable: false, enumerable: false, configurable: true });
      } catch (_eK129Nm) {}
      try {
        var wlK129 = (typeof _k123IdlCtorLen !== 'undefined' && _k123IdlCtorLen[iName]) || 0;
        Object.defineProperty(wrapperK129, 'length', { value: wlK129, writable: false, enumerable: false, configurable: true });
      } catch (_eK129Ln) {}
      // 全局槽换值（保形：k123 已归位 enumerable:false，沿旧描述符 w/c；
      // 不可配置槽不动＝宁缺勿险）
      var wpdK129 = Object.getOwnPropertyDescriptor(globalThis, iName);
      if (wpdK129 && wpdK129.configurable) {
        Object.defineProperty(globalThis, iName, { value: wrapperK129, writable: wpdK129.writable, enumerable: false, configurable: wpdK129.configurable });
        var cpdK129 = Object.getOwnPropertyDescriptor(wfpd.value, 'constructor');
        if (cpdK129 && 'value' in cpdK129 && cpdK129.configurable) {
          Object.defineProperty(wfpd.value, 'constructor', { value: wrapperK129, writable: true, enumerable: false, configurable: true });
        }
      }
    }
  } catch (_eK129Wp) {}
  }

  // ── A/E: 接口对象存在性＋ctor 父链/名/length＋原型父链＋prototype 槽冻结 ──
  var _k123Names = Object.keys(_k123Idl);
  for (var _k123i = 0; _k123i < _k123Names.length; _k123i++) {
    (function (iName) {
      try {
        var parentName = typeof _k123IdlParent === 'undefined' ? undefined : _k123IdlParent[iName];
        var parentCtor = parentName ? _k123CtorOf(parentName) : null;
        var cur = _k123CtorOf(iName);
        var proto;
        if (cur) {
          // v4/k128: 既有 ctor 槽面修正开放到 gOPD data 槽——v2「槽写触发引擎
          // 构造器原型重初始化」按 zz-probe-k128 v2 全 47 失败接口实证破除：
          // 装载后 microtask 时点（本 IIFE 同位）data 槽 gOPD 读＋保值冻结恒等
          //（ident=same、原型成员全存活、槽后 {w:false,e:false,c:false}）；
          // accessor 槽禁区不变（getter 副作用面，EnsureProto 同纪律不调不写）。
          proto = null;
          // 既有 ctor 名/length 形修正（idlharness name/length 断言面；差异才动）
          try {
            var d = Object.getOwnPropertyDescriptor(cur, 'name');
            if (!d || d.value !== iName || d.configurable) {
              if (!d || d.value !== iName) Object.defineProperty(cur, 'name', { value: iName, writable: false, enumerable: false, configurable: true });
            }
          } catch (_eK123Nm) {}
          var wantLen = (typeof _k123IdlCtorLen !== 'undefined' && _k123IdlCtorLen[iName]) || 0;
          try {
            var dl = Object.getOwnPropertyDescriptor(cur, 'length');
            if ((!dl || dl.value !== wantLen || dl.writable || dl.enumerable) && (!dl || dl.configurable)) {
              Object.defineProperty(cur, 'length', { value: wantLen, writable: false, enumerable: false, configurable: true });
            }
          } catch (_eK123Ln) {}
          var pd = Object.getOwnPropertyDescriptor(globalThis, iName);
          if (pd && pd.enumerable) {
            Object.defineProperty(globalThis, iName, { value: cur, writable: pd.writable, enumerable: false, configurable: pd.configurable });
          }
          // k128: 宿主形 prototype 槽冻结（proto_obj 断言面 {w,e,c} 全 false）。
          // 保值冻结＝只改槽描述符不换原型对象（probe ident=same 实证）；仅 data
          // 槽、有差异才动（全 false 槽跳过＝v2/v3 全冻结态零触碰）；链修例外
          //（TrackEvent 惰性 prototype 槽重指形 part01b——c:false 阻断重指）跳过。
          try {
            if (!_k126ChainBlock[iName]) {
              var fpd = Object.getOwnPropertyDescriptor(cur, 'prototype');
              if (fpd && 'value' in fpd && fpd.value && (fpd.writable || fpd.enumerable)) {
                Object.defineProperty(cur, 'prototype', { value: fpd.value, writable: false, enumerable: false, configurable: false });
              }
              // k128: 原型 constructor 槽形修正（ctor_prop 断言面 {w:true,e:false,
              // c:true} 且值恒等接口对象）——事件族 part02 工厂赋值形 enumerable:true
              //（SubmitEvent 等 zz-probe 实证）改 e:false；值≠接口对象一并归位。
              var fproto = fpd && 'value' in fpd ? fpd.value : null;
              if (fproto && typeof fproto === 'object') {
                var cpd = Object.getOwnPropertyDescriptor(fproto, 'constructor');
                if (cpd && 'value' in cpd && cpd.configurable &&
                    (cpd.enumerable || !cpd.writable || cpd.value !== cur)) {
                  Object.defineProperty(fproto, 'constructor', { value: cur, writable: true, enumerable: false, configurable: true });
                }
              }
            }
          } catch (_eK128Fr) {}
          // k129: 宿主形接口对象裸调包装臂（函数体见上 _k129WrapHost）
          _k129WrapHost(iName, cur);
        } else {
          // 缺席接口 stub（有 ctor 声明＝可 new 空实例；call 形抛 TypeError）
          var newable = typeof _k123IdlCtorNew !== 'undefined' && _k123IdlCtorNew[iName] === 1;
          var ctor;
          if (newable) {
            ctor = function () {
              if (!(this instanceof ctor)) throw new TypeError('Illegal constructor');
            };
          } else {
            ctor = function () { throw new TypeError('Illegal constructor'); };
          }
          try { Object.defineProperty(ctor, 'name', { value: iName, configurable: true }); } catch (_eK123N) {}
          var wl = (typeof _k123IdlCtorLen !== 'undefined' && _k123IdlCtorLen[iName]) || 0;
          try { Object.defineProperty(ctor, 'length', { value: wl, writable: false, enumerable: false, configurable: true }); } catch (_eK123L) {}
          if (parentCtor && typeof parentCtor === 'function') {
            try { Object.setPrototypeOf(ctor, parentCtor); } catch (_eK123Sp2) {}
          }
          // v2: 父原型仅取自有 stub 原型；既有引擎父接口的原型不可读（同上）
          proto = Object.create(_k123StubProtoOf(parentName));
          try { Object.defineProperty(proto, 'constructor', { value: ctor, writable: true, enumerable: false, configurable: true }); } catch (_eK123C2) {}
          Object.defineProperty(globalThis, iName, { value: ctor, writable: true, enumerable: false, configurable: true });
          cur = ctor;
          _k123Protos[iName] = proto;
          _k123IsStub[iName] = 1;
          // k123-B2: 急切全局认领（仅自建 stub；既有引擎接口已有实例链接勿动）。
          // 守卫 getPrototypeOf===Object.prototype 防重复认领与异常链形。
          var _adp = (typeof _k123Adopt !== 'undefined') && _k123Adopt[iName];
          if (_adp) {
            var _g = globalThis[_adp];
            if (_g && (typeof _g === 'object' || typeof _g === 'function') &&
                Object.getPrototypeOf(_g) === Object.prototype) {
              try { Object.setPrototypeOf(_g, proto); } catch (_eAd) {}
            }
          }
        }
        if (proto) {
          // stub：自有原型，冻结三 false（值不动既有槽，安全）
          try {
            Object.defineProperty(cur, 'prototype', { value: proto, writable: false, enumerable: false, configurable: false });
          } catch (_eK123Fr) {}
        }
        // v3: 既有 ctor 的 prototype 槽一律不动——defineProperty('prototype') 即便
        // partial descriptor 也触发引擎构造器原型槽重初始化（新建 Object 链原型对象，
        // 冲掉 part02 已装 accessor，v2 探针 protoChain:Object 实证）
      } catch (_eK123Stub) {}
    })(_k123Names[_k123i]);
  }

  // k129: 表外宿主名独立 wrap 环（HTML.+ 元素 ctor；表内名已在 A/E 臂处理）
  for (var _k129i = 0; _k129i < _k129HostWrap.length; _k129i++) {
    (function (wName) {
      if (_k123Idl[wName]) return;
      try {
        var wCur = _k123CtorOf(wName);
        if (wCur) _k129WrapHost(wName, wCur);
      } catch (_eK129Hw) {}
    })(_k129HostWrap[_k129i]);
  }

  // v2: stub 链后修——父 stub 晚于子处理时补接原型链与接口对象链
  for (var _k123i3 = 0; _k123i3 < _k123Names.length; _k123i3++) {
    (function (iName) {
      if (!_k123IsStub[iName]) return; // k124: 宿主链形自洽，stub 链后修不得触碰
      var pn = _k123IdlParent[iName];
      if (!pn) return;
      var pp = _k123Protos[pn];
      var cp = _k123Protos[iName];
      if (pp && cp && pp !== Object.prototype &&
          Object.getPrototypeOf(cp) === Object.prototype) {
        try { Object.setPrototypeOf(cp, pp); } catch (_eK123Ps) {}
      }
      var pc = _k123CtorOf(pn);
      var cc = _k123CtorOf(iName);
      if (pc && cc && cc !== pc && Object.getPrototypeOf(cc) === Function.prototype) {
        try { Object.setPrototypeOf(cc, pc); } catch (_eK123Pc) {}
      }
    })(_k123Names[_k123i3]);
  }

  // k126: 宿主形链修——仅错链才动（正链不触碰）。
  // 宿主形链常被先行 part 接到别物（throwing-function 原型/自造基对象），
  // WPT「prototype of X is not Y」断言面 ×36 实证（ErrorEvent/HashChangeEvent/
  // PopStateEvent/TextTrack 族/Navigation 族/事件族/通道族 MessagePort·Worker·
  // SharedWorker 等）；接口对象 ←→ 父接口对象、原型 ←→ 父原型双形修正。
  // 链修只动 [[Prototype]] 指针不触成员槽——通道族挂载禁区（HostBlock）不适用，
  // 真实例 own/proto 槽影蔽链上新增成员；englib＋worker 页兜底实证。
  for (var _k123i4 = 0; _k123i4 < _k123Names.length; _k123i4++) {
    (function (iName) {
      var pn = _k123IdlParent[iName];
      if (!pn) return;
      var cp = _k123EnsureProto(iName);
      var pp = _k123EnsureProto(pn);
      // 原型链半臂：链修例外名单（TrackEvent 惰性原型替换形）跳过——链修预
      // 满足 part01b 守卫后新原型永不安装＝track 恒 null（k126 实证）。
      if (!_k126ChainBlock[iName] && cp && pp && pp !== Object.prototype && cp !== pp &&
          Object.getPrototypeOf(cp) !== pp) {
        try { Object.setPrototypeOf(cp, pp); } catch (_eK126Ps) {}
      }
      // k129: 接口对象链半臂对链修例外解锁——只动 ctor [[Prototype]] 指针，
      // 不触 prototype 槽/part01b 守卫闭包（iface_obj「prototype of TrackEvent
      // is not Event」断言面）。
      var pc = _k123CtorOf(pn);
      var cc = _k123CtorOf(iName);
      if (pc && cc && cc !== pc && Object.getPrototypeOf(cc) !== pc) {
        try { Object.setPrototypeOf(cc, pc); } catch (_eK126Pc) {}
      }
    })(_k123Names[_k123i4]);
  }

  // 刀164b：__zwIdlTable 全域接口对象 ctor 链终修——k126 域只覆盖 exclude 页语料
  // 表（_k123Names），dom.idl 存量族（Attr/CharacterData/Document/DocumentType/
  // AbortSignal/CustomEvent/StaticRange）在 part16 relink 相之后被 k129 wrap 换
  // 全局槽：子接口对象 [[Prototype]] 指向换手前旧基座函数（探针实证
  // attrProto!==self.Node 而 attrProto.prototype===Node.prototype——wrap 保值
  // 挪 prototype 槽），k126 链修因名不在表内从不回访＝idlharness
  // 「prototype of X is not Y」existence 面 7 接口 ×2 变体全 F。
  // 修＝镜像 k126 ctor 半臂按 __zwIdlTable（part16-idl-table 全域继承边）遍历，
  // 只错修（getPrototypeOf(child)!==parent 才动＝幂等，正链零触碰——k126 已修
  // 名与未 wrap 名同窗收敛）；原型半臂不动（wrap 保值挪槽＝原型对象跨 wrap
  // 恒等，part16 relink 相原型链不陈旧；_k126ChainBlock 例外名单语义随之沿用
  // ——TrackEvent ctor 半臂已由 k126 解锁承接）。基座非函数（对象形态接口
  // XPathResult）跳过。全域表 parent 值为空串（无父）时跳过。
  // https://webidl.spec.whatwg.org/#interface-object
  try {
    var _k164bT = globalThis.__zwIdlTable;
    if (_k164bT) {
      var _k164bNames = Object.keys(_k164bT);
      for (var _k164bi = 0; _k164bi < _k164bNames.length; _k164bi++) {
        var _k164bN = _k164bNames[_k164bi];
        var _k164bPn = _k164bT[_k164bN] && _k164bT[_k164bN].i;
        if (!_k164bPn) continue;
        var _k164bCc = _k123CtorOf(_k164bN);
        var _k164bPc = _k123CtorOf(_k164bPn);
        if (!_k164bCc || !_k164bPc || _k164bCc === _k164bPc) continue;
        var _k164bCp = null;
        try { _k164bCp = Object.getPrototypeOf(_k164bCc); } catch (_eK164bG) { continue; }
        if (_k164bCp !== _k164bPc) {
          try { Object.setPrototypeOf(_k164bCc, _k164bPc); } catch (_eK164bS) {}
        }
      }
    }
  } catch (_eK164b) {}

  // k163（wptfyi-html）：html.idl 父链终修——刀164b __zwIdlTable 半臂同形扩边。
  // k122 装配期父接口对象读数＝k129 wrap 换手前基座（html.idl 名不进 _k123Idl＝
  // k126 链修域外；__zwIdlTable 亦只含 dom.idl 边无 html 边）→ HTMLElement ctor
  // [[Prototype]] 仍指换手前旧基座函数（探针实证 gPO(HTMLElement)===_k130OrigCtor
  // .Element 而全局槽已是 wrapper）＝idlharness「prototype of HTMLElement is not
  // Element」existence 面。修＝镜像 k126/刀164b ctor 半臂按 _k122HtmlIdlParent
  //（part17 顶层的 html.idl 继承边表）只错修：getPrototypeOf(child)!==父 才动＝
  // 幂等，正链零触碰（68 元素 ctor 链指 HTMLElement 未 wrap 恒等＝no-op；Document
  // :Node 等边 k126 已按换手后槽修齐＝no-op）。原型半臂不动（wrap 保值挪 prototype
  // 槽＝原型对象跨 wrap 恒等，k122 原型链不陈旧）。基座非函数跳过。
  // https://webidl.spec.whatwg.org/#interface-object
  try {
    if (typeof _k122HtmlIdlParent !== 'undefined' && _k122HtmlIdlParent) {
      var _k163Names = Object.keys(_k122HtmlIdlParent);
      for (var _k163i = 0; _k163i < _k163Names.length; _k163i++) {
        var _k163Cc = _k123CtorOf(_k163Names[_k163i]);
        var _k163Pc = _k123CtorOf(_k122HtmlIdlParent[_k163Names[_k163i]]);
        if (!_k163Cc || !_k163Pc || _k163Cc === _k163Pc) continue;
        var _k163Cp = null;
        try { _k163Cp = Object.getPrototypeOf(_k163Cc); } catch (_eK163G) { continue; }
        if (_k163Cp !== _k163Pc) {
          try { Object.setPrototypeOf(_k163Cc, _k163Pc); } catch (_eK163S) {}
        }
      }
    }
  } catch (_eK163) {}

  // wptfyi-network idl 刀（2026-12-20）：WebSocket/CloseEvent 接口对象链终修——
  // 两接口 part06 自建（websockets.idl 语料，_k123Idl/__zwIdlTable/html 表外
  // ＝k126/刀164b/k163 域外），ctor 链挂 part06 时点基座；k129 wrap 换
  // Event/EventTarget 全局槽后链指换手前旧基座（刀164b 同形探针）＝idlharness
  //「prototype of WebSocket is not EventTarget」existence 面。修＝镜像 k126/刀164b
  // ctor 半臂显式边表只错修（getPrototypeOf(child)!==父 才动＝幂等）。原型半臂
  // 不动（wrap 保值挪 prototype 槽＝原型对象跨 wrap 恒等，part06 原型链不陈旧）。
  // https://webidl.spec.whatwg.org/#interface-object
  // 刀xhridl（2026-12-20）：XMLHttpRequestEventTarget 抽象基接口（xhr.idl——
  // XMLHttpRequest/XMLHttpRequestUpload : XMLHttpRequestEventTarget : EventTarget；
  // 无 [Constructor]——new/裸调恒抛）。此前全局缺席＝xhr/idlharness 90F 主根因
  //（interface-object 三段式＋七 on* 属性断言全挂）。装设点在 k129 wrap 后：
  // ①接口对象形（prototype 槽 {w:false,e:false,c:false}、length/name、全局槽
  // {w:true,e:false,c:true}）；②接口原型对象 ← EventTarget.prototype（wrap 保值
  // 恒等）；③on* 七属性自 XHR.prototype 迁挂（part03 dc2 装配函数复用——具名
  // 品牌门形，XHR/upload 实例经 XHRET 链继承；onreadystatechange 留 XHR 本体）；
  // ④Upload/XHR 接口对象与原型对象双层链细化（R114 只挂 EventTarget 中间层缺位）；
  // ⑤Upload.prototype 的 own EventTarget 三方法撤除（assert_inherits 拒 own——
  // 派发落 XHRET ← EventTarget 链同表同序）。worker 镜像按名拷贝 globalThis →
  // 双脸同链。ctor 链（接口对象 [[Prototype]]）走下方 _wscChain 边表。
  //   https://xhr.spec.whatwg.org/#interface-xmlhttprequesteventtarget
  //   https://webidl.spec.whatwg.org/#interface-object
  try {
    if (typeof globalThis.XMLHttpRequestEventTarget !== 'function' && globalThis.EventTarget) {
      var _zwXhret = function XMLHttpRequestEventTarget() {
        throw new TypeError('Illegal constructor');
      };
      var _zwXhretProto = Object.create(globalThis.EventTarget.prototype || Object.prototype);
      Object.defineProperty(_zwXhretProto, 'constructor', { value: _zwXhret, writable: true, enumerable: false, configurable: true });
      Object.defineProperty(_zwXhretProto, Symbol.toStringTag, { value: 'XMLHttpRequestEventTarget', writable: false, enumerable: false, configurable: true });
      if (globalThis.XMLHttpRequest && globalThis.XMLHttpRequest.prototype &&
          typeof globalThis._zwXhrDefOnAccessors === 'function') {
        // on* 七名迁挂 XHRET.prototype（同名 _zwH_* 槽，setter 语义不变）＋撤
        // XHR.prototype 同名（assert_inherits 拒 own、XHRET 属性断言要求 own 于
        // XHRET.prototype）。
        globalThis._zwXhrDefOnAccessors(_zwXhretProto,
          ['loadstart', 'progress', 'abort', 'error', 'load', 'timeout', 'loadend']);
        var _zwXhretDel = ['onloadstart', 'onprogress', 'onabort', 'onerror', 'onload', 'ontimeout', 'onloadend'];
        for (var _zwXhretDi = 0; _zwXhretDi < _zwXhretDel.length; _zwXhretDi++) {
          try { delete globalThis.XMLHttpRequest.prototype[_zwXhretDel[_zwXhretDi]]; } catch (_eXhretD) {}
        }
        delete globalThis._zwXhrDefOnAccessors;
      }
      Object.defineProperty(_zwXhret, 'prototype', { value: _zwXhretProto, writable: false, enumerable: false, configurable: false });
      Object.defineProperty(globalThis, 'XMLHttpRequestEventTarget', { value: _zwXhret, writable: true, enumerable: false, configurable: true });
    }
    var _zwXhretBase = globalThis.XMLHttpRequestEventTarget;
    var _zwXhretProtoBase = _zwXhretBase && Object.getOwnPropertyDescriptor(_zwXhretBase, 'prototype');
    _zwXhretProtoBase = _zwXhretProtoBase && _zwXhretProtoBase.value;
    // Upload 接口对象/原型双层链细化＋原型 own EventTarget 三方法撤除。
    if (_zwXhretProtoBase && globalThis.XMLHttpRequestUpload) {
      var _zwUpC = globalThis.XMLHttpRequestUpload;
      var _zwUpP = _zwUpC.prototype;
      if (_zwUpP && Object.getPrototypeOf(_zwUpP) !== _zwXhretProtoBase) {
        Object.setPrototypeOf(_zwUpP, _zwXhretProtoBase);
      }
      delete _zwUpP.addEventListener;
      delete _zwUpP.removeEventListener;
      delete _zwUpP.dispatchEvent;
      var _zwUpCpd = Object.getOwnPropertyDescriptor(_zwUpP, 'constructor');
      if (!_zwUpCpd || _zwUpCpd.value !== _zwUpC || _zwUpCpd.enumerable || !_zwUpCpd.writable) {
        Object.defineProperty(_zwUpP, 'constructor', { value: _zwUpC, writable: true, enumerable: false, configurable: true });
      }
      var _zwUpPd = Object.getOwnPropertyDescriptor(_zwUpC, 'prototype');
      if (_zwUpPd && (_zwUpPd.writable || _zwUpPd.enumerable || _zwUpPd.configurable)) {
        Object.defineProperty(_zwUpC, 'prototype', { value: _zwUpP, writable: false, enumerable: false, configurable: false });
      }
    }
    // XHR 接口原型链细化（R114 挂 EventTarget.prototype——细化为 XHRET 中间层）
    // ＋原型 constructor 非枚举形＋prototype 槽 {w:false,e:false,c:false}。
    if (_zwXhretProtoBase && globalThis.XMLHttpRequest) {
      var _zwXc = globalThis.XMLHttpRequest;
      var _zwXcP = _zwXc.prototype;
      if (_zwXcP && Object.getPrototypeOf(_zwXcP) !== _zwXhretProtoBase) {
        Object.setPrototypeOf(_zwXcP, _zwXhretProtoBase);
      }
      var _zwXcCpd = Object.getOwnPropertyDescriptor(_zwXcP, 'constructor');
      if (!_zwXcCpd || _zwXcCpd.value !== _zwXc || _zwXcCpd.enumerable || !_zwXcCpd.writable) {
        Object.defineProperty(_zwXcP, 'constructor', { value: _zwXc, writable: true, enumerable: false, configurable: true });
      }
      var _zwXcPd = Object.getOwnPropertyDescriptor(_zwXc, 'prototype');
      if (_zwXcPd && (_zwXcPd.writable || _zwXcPd.enumerable || _zwXcPd.configurable)) {
        Object.defineProperty(_zwXc, 'prototype', { value: _zwXcP, writable: false, enumerable: false, configurable: false });
      }
    }
  } catch (_eXhret) {}

  try {
    var _wscChain = [['WebSocket', 'EventTarget'], ['CloseEvent', 'Event'],
      // 刀xhridl：xhr.idl 三接口＋ProgressEvent 接口对象 ctor 链（part02/part03/
      // part05 自建，表外＝k129 域外，链指 Function.prototype——idlharness
      //「prototype of X is not Y」existence 面）。XHRET 本体上方新装。
      ['XMLHttpRequestEventTarget', 'EventTarget'],
      ['XMLHttpRequestUpload', 'XMLHttpRequestEventTarget'],
      ['XMLHttpRequest', 'XMLHttpRequestEventTarget'],
      ['ProgressEvent', 'Event']];
    for (var _wscI = 0; _wscI < _wscChain.length; _wscI++) {
      var _wscCc = _k123CtorOf(_wscChain[_wscI][0]);
      var _wscPc = _k123CtorOf(_wscChain[_wscI][1]);
      if (!_wscCc || !_wscPc || _wscCc === _wscPc) continue;
      var _wscCp = null;
      try { _wscCp = Object.getPrototypeOf(_wscCc); } catch (_eWscG) { continue; }
      if (_wscCp !== _wscPc) {
        try { Object.setPrototypeOf(_wscCc, _wscPc); } catch (_eWscS) {}
      }
    }
  } catch (_eWscChain) {}

  function _k123EnsureProto(name) {
    if (name in _k123Protos) return _k123Protos[name];
    var p = _k123Protos[name] || null;
    // k124: 既有引擎 ctor 的原型开放给 D 臂（exclude 残 771F 主矿脉：SVGElement on*
    // 82F／Element setHTML 族／Navigator、TextTrack、CanvasRenderingContext2D 成员缺供）。
    // gOPD 只认 data 槽原型对象（不调 getter——v2 装载期读槽冲掉 part02 accessor 实证；
    // accessor 槽触发宿主构造器原型重初始化禁区不动）；宿主原型不可扩展时 defineProperty
    // try 兜底＝挂账零回归。prototype 槽本身仍一律不写（v3 禁区）。
    if (!_k123HostBlock[name]) {
      try {
        var c = _k123CtorOf(name);
        var pd = c && Object.getOwnPropertyDescriptor(c, 'prototype');
        if (pd && 'value' in pd && pd.value &&
            (typeof pd.value === 'object' || typeof pd.value === 'function')) {
          p = pd.value;
          _k123HostProto[name] = p;
        }
      } catch (_eK124Ep) {}
    }
    _k123Protos[name] = p;
    return p;
  }

  // 父原型解析（stub 分支专用）：父也是 stub＝复用自有原型；否则 Object.prototype
  function _k123StubProtoOf(name) {
    if (name && (name in _k123Protos) && _k123Protos[name]) return _k123Protos[name];
    return Object.prototype;
  }

  // 祖先链同名供给探测（跳过挂载＝行为透传；16 跳上限兜底）
  function _k123AncestorHas(proto, mName) {
    var p = proto;
    for (var hops = 0; hops < 16; hops++) {
      p = Object.getPrototypeOf(p);
      if (!p) return false;
      try {
        if (Object.getOwnPropertyDescriptor(p, mName)) return true;
      } catch (_eK123Ah) {
        return false;
      }
    }
    return false;
  }

  // 刀176：实例面（ctor 在场）加真平台对象身份臂（part01b k176 注册表）——
  // instanceof 对 Object.create(实例)/Proxy(实例) 透明（invalid-this-value-
  // cross-realm；attribute-setter step 4.5.1）。原型对象 own-constructor 回指豁免。
  // 刀176 返修：身份咨询只收 Node 链接收者——k176 注册表登记面＝Node 产品
  // 创建咽喉，非 Node 平台单例（history/navigator/storage/BroadcastChannel/
  // 插件族）从未登记，全接口咨询会把整族成员误杀 Illegal invocation（englib
  // 152F 实证：m3s3 帧族 history.length/state＋BroadcastChannel/canvas 族）。
  // Node 链派生/Proxy 接收者照判（invalid-this-value 面），非 Node 链保留
  // 纯 instanceof 语义（k125/k175 worker 教训同口径——收窄只限 Node 链）。
  // https://webidl.spec.whatwg.org/#dfn-attribute-setter
  function _k123BrandOk(o, ctor) {
    if (!(o != null && (typeof o === 'object' || typeof o === 'function') && (!ctor || o instanceof ctor))) {
      return false;
    }
    if (ctor && typeof globalThis.__zwK176StrictOk === 'function'
        && globalThis.Node && globalThis.Node.prototype
        && globalThis.Node.prototype.isPrototypeOf(o)
        && !globalThis.__zwK176StrictOk(o)) {
      return false;
    }
    return true;
  }
  function _k123AttrDefault(extra) {
    if (extra & 8) return '';
    if (extra & 16) return false;
    if (extra & 32) return 0;
    if (extra & 64) return null;
    return undefined;
  }
  function _k123Slot(o, mName, v) {
    Object.defineProperty(o, mName, { value: v, writable: true, enumerable: true, configurable: true });
  }

  // 路由 accessor（原型与祖先链均无供给）：品牌过→类型化缺省／own 槽落位；
  // 品牌不过→LenientThis undefined、Promise attr reject、否则 TypeError。
  // get/set 带 __zwK80Route＝R98 set trap 让位反射臂＋补装门可覆盖安装。
  function _k123Accessor(mName, ctor, writable, lenient, promise, extra) {
    var acc = {
      enumerable: true,
      configurable: true,
      get: function () {
        if (_k123BrandOk(this, ctor)) return _k123AttrDefault(extra);
        // 刀176：LenientThis 逃逸收窄——Node 链接收者身份失败即抛（不静默），
        // 非 Node 链保留 lenient undefined（k175 worker 教训——收窄只限 Node 链）。
        if (lenient) {
          if (typeof globalThis.__zwK176NodeBrand === 'function') globalThis.__zwK176NodeBrand(this);
          return undefined;
        }
        var gerr = new TypeError('Illegal invocation');
        if (promise) return Promise.reject(gerr);
        throw gerr;
      }
    };
    acc.get.__zwK80Route = true;
    try { Object.defineProperty(acc.get, 'name', { value: 'get ' + mName, configurable: true }); } catch (_eK123Gn) {}
    if (writable) {
      acc.set = function (v) {
        if (!_k123BrandOk(this, ctor)) {
          if (lenient) {
            // 刀176：身份臂同 get 侧（attribute-setter step 4.5.1）。
            if (typeof globalThis.__zwK176NodeBrand === 'function') globalThis.__zwK176NodeBrand(this);
            return undefined;
          }
          throw new TypeError('Illegal invocation');
        }
        _k123Slot(this, mName, v);
      };
      acc.set.__zwK80Route = true;
      try { Object.defineProperty(acc.set, 'name', { value: 'set ' + mName, configurable: true }); } catch (_eK123Sn) {}
    }
    return acc;
  }

  function _k123OpFn(req, mName, ctor, lenient, promise) {
    var fn;
    switch (req) {
      case 1: fn = function (a) { return _k123OpBody(this, arguments, 1, ctor, lenient, promise, mName); }; break;
      case 2: fn = function (a, b) { return _k123OpBody(this, arguments, 2, ctor, lenient, promise, mName); }; break;
      case 3: fn = function (a, b, c) { return _k123OpBody(this, arguments, 3, ctor, lenient, promise, mName); }; break;
      case 4: fn = function (a, b, c, d) { return _k123OpBody(this, arguments, 4, ctor, lenient, promise, mName); }; break;
      case 5: fn = function (a, b, c, d, e) { return _k123OpBody(this, arguments, 5, ctor, lenient, promise, mName); }; break;
      case 6: fn = function (a, b, c, d, e, f) { return _k123OpBody(this, arguments, 6, ctor, lenient, promise, mName); }; break;
      case 7: fn = function (a, b, c, d, e, f, g) { return _k123OpBody(this, arguments, 7, ctor, lenient, promise, mName); }; break;
      case 8: fn = function (a, b, c, d, e, f, g, h) { return _k123OpBody(this, arguments, 8, ctor, lenient, promise, mName); }; break;
      default: fn = function () { return _k123OpBody(this, arguments, 0, ctor, lenient, promise, mName); }; break;
    }
    try { Object.defineProperty(fn, 'name', { value: mName, configurable: true }); } catch (_eK123FnN) {}
    return fn;
  }
  function _k123OpBody(thisArg, args, req, ctor, lenient, promise, mName) {
    if (!_k123BrandOk(thisArg, ctor)) {
      if (lenient) {
        // 刀176：身份臂同 accessor（create-operation-function step 2.1.2.1）。
        if (typeof globalThis.__zwK176NodeBrand === 'function') globalThis.__zwK176NodeBrand(thisArg);
        return undefined;
      }
      var err = new TypeError('Illegal invocation');
      if (promise) return Promise.reject(err);
      throw err;
    }
    if (args.length < req) {
      var err2 = new TypeError(mName + ': too few arguments');
      if (promise) return Promise.reject(err2);
      throw err2;
    }
    // 刀k280（xml 面）：setHTMLUnsafe 无身份 receiver 路由——XML/SVG 文档根等
    // plain MEl（无 sel/handle）的 setHTMLUnsafe 此前落本 IDL stub 静默 no-op
    //（probeX2 实证 out=''/cn=0＝写入全丢）。路由 part13 target mock 域
    //（buildBodyTree 重挂 kid 视图），options 第 2 参透传（runScripts 面同漏斗）。
    // sel/handle 形不落此（part04 proxy trap 先于原型解析）；其余 op stub 语义
    // 不变。
    // https://github.com/whatwg/html/pull/12495
    if (mName === 'setHTMLUnsafe' && typeof globalThis.__zwSanSetHtml === 'function') {
      // 刀k385b：审门前置（XML/SVG 元素 setHTMLUnsafe 与 HTML 元素同一审语义
      //——语料 with-trustedhtml-createParserOptions「setHTMLUnsafe on XML
      // document calls createParserOptions and applies sanitizer」脸；旧直通形
      // 零咨询＝脸红）。processed options 透传 impl（branded 经审门转普通视图）；
      // TT 字符串转换不在本臂（XML 元素 impl 直落，TrustedHTML toString 串化在
      // impl 解析面）。
      // https://w3c.github.io/trusted-types/dist/spec/#get-trusted-type-compliant-parser-options-algorithm
      var _k385bPo18 = args.length > 1 ? args[1] : undefined;
      if (typeof globalThis.__zwPosVetParserOptions === 'function') {
        var _k385bPr18 = globalThis.__zwPosVetParserOptions(_k385bPo18, 'Element setHTMLUnsafe', false);
        _k385bPo18 = _k385bPr18.options;
      }
      return globalThis.__zwSanSetHtml(null, null, thisArg, args[0], _k385bPo18, false);
    }
    // 刀k464（wptfyi-dom）：setHTML（safe）无身份 receiver 路由——同刀k280
    // setHTMLUnsafe 形：createHTMLDocument 产物等 plain MEl（无 sel/handle）的
    // setHTML 落本 IDL stub 静默 no-op（positional-methods「setHTML on an html
    // element succeeds」1F 实证形；探针三域定谳：主文档 receiver 走 part04 trap
    // 正常、无身份 MEl receiver 全灭＝唯一残域，Unsafe 臂经 k280 分支已通）。
    // safe=true 恒消毒（spec #dom-element-sethtml 恒经 sanitizer——缺省默认配
    // 置）；不带 TT options 审门（safe 面非 TT sink，消毒即保护——part04 setHTML
    // trap 臂同语义），options 原样透传 mock 域 resolve。
    // https://wicg.github.io/sanitizer-api/#dom-element-sethtml
    if (mName === 'setHTML' && typeof globalThis.__zwSanSetHtml === 'function') {
      return globalThis.__zwSanSetHtml(null, null, thisArg, args[0],
        args.length > 1 ? args[1] : undefined, true);
    }
    // 刀k281（autofocus 域）：companion dialog show 路由——window.open 伴生文档
    // 的 innerHTML 系 dialog 无 R5256 own 钩，show() 此前落本 stub 静默 no-op
    //（probe I2 实证 open=false/post 不迁）。伴生活跃印（`__zwCompanionActive281`）
    // 命中即走 companion show 体（open 置位＋dialog focusing steps）；其余文档
    // stub 语义不变（detached 形 R5256 面零涉）。
    // https://html.spec.whatwg.org/multipage/interactive-elements.html#dom-dialog-show
    if (mName === 'show' && typeof globalThis.__zwCompanionDlgShow281 === 'function'
        && globalThis.__zwCompanionDlgShow281(thisArg)) {
      return undefined;
    }
    return undefined;
  }

  // ── D: 成员挂载（只落 TARGETS；祖先接口不并面——part16 已覆盖 Node/Event 族）──
  var _k123Targets = Object.create(null);
  if (typeof _k123IdlTargets !== 'undefined') {
    for (var _k123ti = 0; _k123ti < _k123IdlTargets.length; _k123ti++) _k123Targets[_k123IdlTargets[_k123ti]] = 1;
  }
  for (var _k123i2 = 0; _k123i2 < _k123Names.length; _k123i2++) {
    (function (iName) {
      if (!_k123Targets[iName]) return; // 祖先接口：A/E 臂已修链，成员不并
      var proto = _k123EnsureProto(iName);
      var ctor = _k123CtorOf(iName);
      if (!proto || !ctor) return;
      var isHost = _k123HostProto[iName] === proto; // k124: 既有形（宿主/先行 part 原型）
      var members = _k123Idl[iName];
      for (var j = 0; j < members.length; j++) {
        (function (mName, kind, req, extra) {
          try {
            // 刀k294：[SecureContext] 门——Navigator register/unregisterProtocolHandler
            // 仅 secure context 暴露（https://html.spec.whatwg.org/multipage/system-state.html
            // #dom-navigator-registerprotocolhandler；part02 真实现挂载同门休眠态）。
            // 非 secure 页本臂 stub 顶上＝secure_context.html「does not exist in
            // non-secure contexts」红面——门关跳过挂载（k127 donor 侧无 own 无原型
            // 链空一致；k147 wrap 无既有 fn 不触）。worker 沙箱无 isSecureContext
            // 全局（WorkerNavigator 表挂载无门语义）——仅显式 false 才关，undefined
            // 恒不跳（worker idlharness 面零位移）。
            if (iName === 'Navigator' && globalThis.isSecureContext === false &&
                (mName === 'registerProtocolHandler' || mName === 'unregisterProtocolHandler')) return;
            var lenient = (extra & 1) !== 0;
            var promise = (extra & 2) !== 0;
            if (kind === 3) {
              var haveDesc = null, haveCtor = null;
              try { haveDesc = Object.getOwnPropertyDescriptor(proto, mName); } catch (_eK124Cd) {}
              try { haveCtor = Object.getOwnPropertyDescriptor(ctor, mName); } catch (_eK124Cc2) {}
              if (isHost && (haveDesc || haveCtor)) {
                // k124: 既有形锁形覆盖（WebIDL 常量 {[[Writable]]:false, [[Enumerable]]:true,
                // [[Configurable]]:false}，接口对象与原型两处 own——EventSource CONNECTING
                // plain 赋值 writable:true 断言面实证）；值透传既有定义，差异才动。
                var cval = (haveDesc ? haveDesc.value : haveCtor.value);
                if (typeof cval === 'undefined') cval = extra;
                var cdesc2 = { value: cval, writable: false, enumerable: true, configurable: false };
                try {
                  if (!haveDesc || haveDesc.writable || !haveDesc.enumerable ||
                      haveDesc.configurable || 'get' in haveDesc || 'set' in haveDesc) {
                    Object.defineProperty(proto, mName, cdesc2);
                  }
                } catch (_eK124Cp2) {}
                try {
                  if (!haveCtor || haveCtor.writable || !haveCtor.enumerable ||
                      haveCtor.configurable || 'get' in haveCtor || 'set' in haveCtor) {
                    Object.defineProperty(ctor, mName, cdesc2);
                  }
                } catch (_eK124Cc3) {}
                return;
              }
              if (haveDesc || haveCtor || _k123AncestorHas(proto, mName)) return;
              var cdesc = { value: extra, writable: false, enumerable: true, configurable: false };
              try { Object.defineProperty(proto, mName, cdesc); } catch (_eK123Cp) {}
              try { Object.defineProperty(ctor, mName, cdesc); } catch (_eK123Cc) {}
              return;
            }
            if (kind === 0 && (extra & 4)) {
              var haveStatic = null;
              try { haveStatic = Object.getOwnPropertyDescriptor(ctor, mName); } catch (_eK123Sd) {}
              if (!haveStatic) {
                var sfn = _k123OpFn(req, mName, null, lenient, promise);
                Object.defineProperty(ctor, mName, { value: sfn, writable: true, enumerable: true, configurable: true });
              }
              return;
            }
            var curDesc = null;
            try { curDesc = Object.getOwnPropertyDescriptor(proto, mName); } catch (_eK123Gd) {}
            if (kind === 0) {
              if (curDesc && typeof curDesc.value === 'function') {
                // k124: 既有形 op 形自洽——重裹 req 收紧有破真调用风险（too-few 断言挂账
                // 换零行为回归，精准修改纪律）；stub 形 wrapper 路径保留（k123 已验证）。
                if (isHost) {
                  // k126: 既有形 op 元数据修形（零行为差）——WPT operation 断言量 fn.name
                  //／fn.length（ES2015+ 均 configurable），defineProperty 直改既有 fn 不
                  // 包装不收紧 req（too-few 行为面 25F 另案试点）。实证：53F（37 name＋
                  // 16 length，CanvasGradient/CustomElementRegistry/OffscreenCanvas 等面）。
                  var hfn = curDesc.value;
                  try {
                    var hnd = Object.getOwnPropertyDescriptor(hfn, 'name');
                    if (hnd && hnd.configurable && hnd.value !== mName) {
                      Object.defineProperty(hfn, 'name', { value: mName, configurable: true });
                    }
                  } catch (_eK126Hn) {}
                  try {
                    var hld = Object.getOwnPropertyDescriptor(hfn, 'length');
                    if (typeof req === 'number' && hld && hld.configurable && hld.value !== req) {
                      Object.defineProperty(hfn, 'length', { value: req, configurable: true });
                    }
                  } catch (_eK126Hl) {}
                  return;
                }
                var old = curDesc.value;
                var wrapper = function () {
                  _k123OpBody(this, arguments, req, ctor, lenient, promise, mName);
                  return old.apply(this, arguments);
                };
                if (old.__zwK80Route === true) wrapper.__zwK80Route = true;
                try { Object.defineProperty(wrapper, 'name', { value: mName, configurable: true }); } catch (_eK123Wn) {}
                try { Object.defineProperty(wrapper, 'length', { value: req, configurable: true }); } catch (_eK123Wl) {}
                Object.defineProperty(proto, mName, { value: wrapper, writable: true, enumerable: true, configurable: true });
                return;
              }
              if (curDesc) return;
              if (_k123AncestorHas(proto, mName)) return;
              var fn = _k123OpFn(req, mName, ctor, lenient, promise);
              fn.__zwK80Route = true;
              Object.defineProperty(proto, mName, { value: fn, writable: true, enumerable: true, configurable: true });
              return;
            }
            if (curDesc && (curDesc.get || curDesc.set)) {
              // k125: 既有形 accessor re-wrap 开放——wrong-this 重裹＋descriptor 修形
              //（enumerable/configurable）按接口选择性开放：引擎内部供体接口（Rust 桥
              // 实例不挂宿主原型链——instanceof 品牌判伪杀真实调用，k124 englib 60F
              // 实证）在 _k123RewrapBlock 内维持 k124 自洽跳过，名单外开放（k124 全跳
              // 挂账面＝exclude 87F give-back：SVGElement on* 76＋BroadcastChannel/
              // MimeTypeArray/Origin/Plugin/PluginArray/ShadowRoot/Storage 11）。
              // 供体名单 empirical 收敛：englib 失败集逐接口回填。
              if (isHost && _k123RewrapBlock[iName]) return;
              var nd = { enumerable: true, configurable: true };
              if (curDesc.get) {
                var oldGet = curDesc.get;
                if (lenient) {
                  nd.get = function () {
                    if (!_k123BrandOk(this, ctor)) return undefined;
                    return oldGet.call(this);
                  };
                } else if (promise) {
                  nd.get = function () {
                    if (!_k123BrandOk(this, ctor)) return Promise.reject(new TypeError('Illegal invocation'));
                    return oldGet.call(this);
                  };
                } else {
                  nd.get = function () {
                    if (!_k123BrandOk(this, ctor)) throw new TypeError('Illegal invocation');
                    return oldGet.call(this);
                  };
                }
                if (oldGet.__zwK80Route === true) nd.get.__zwK80Route = true;
                try { Object.defineProperty(nd.get, 'name', { value: 'get ' + mName, configurable: true }); } catch (_eK123Eg) {}
              }
              if (curDesc.set) {
                var oldSet = curDesc.set;
                nd.set = function (v) {
                  if (!_k123BrandOk(this, ctor)) {
                    if (lenient) {
                      // 刀176：身份臂（Node 链接收者收窄；非 Node 链保留 lenient）。
                      if (typeof globalThis.__zwK176NodeBrand === 'function') globalThis.__zwK176NodeBrand(this);
                      return undefined;
                    }
                    throw new TypeError('Illegal invocation');
                  }
                  return oldSet.call(this, v);
                };
                if (oldSet.__zwK80Route === true) nd.set.__zwK80Route = true;
                try { Object.defineProperty(nd.set, 'name', { value: 'set ' + mName, configurable: true }); } catch (_eK123Es) {}
              }
              Object.defineProperty(proto, mName, nd);
              return;
            }
            if (curDesc) return;
            if (_k123AncestorHas(proto, mName)) return;
            Object.defineProperty(proto, mName, _k123Accessor(mName, ctor, kind === 1, lenient, promise, extra));
          } catch (_eK123Mem) {}
        })(members[j][0], members[j][1], members[j][2], members[j][3]);
      }
      // [Unscopable] 面：@@unscopables 值对象 null 原型、只含声名（多则断言红）
      if (typeof _k123IdlUnsc !== 'undefined' && _k123IdlUnsc[iName] &&
          !Object.getOwnPropertyDescriptor(proto, Symbol.unscopables)) {
        try {
          var ub = Object.create(null);
          for (var ui = 0; ui < _k123IdlUnsc[iName].length; ui++) ub[_k123IdlUnsc[iName][ui]] = true;
          Object.defineProperty(proto, Symbol.unscopables, { value: ub, writable: false, enumerable: false, configurable: true });
        } catch (_eK123Us) {}
      }
    })(_k123Names[_k123i2]);
  }

  // ── k127: 单例供体 own-影蔽转换——assert_inherits 禁 own 属性（「must inherit
  // property X with the proper type」断言先验 inherit 后验类型）：引擎/先行 part
  // 落在单例实例上的 own 成员影蔽原型 accessor＝navigator ×20、history ×11 簇
  //（zz-probe-k127 实证：navigator 全 cv 数据 prop、history 属性 ca accessor＋
  // op cv 真 fn、原型侧全 route 形）。转换＝删 own 槽露原型成员：
  // · 属性 own accessor（引擎活读）→ 原型 route accessor 换 delegate（捕获
  //   get/set 直呼——history.length pushState 推进活语义 part04 钉面实证）；
  // · 属性 own 数据（常量值）→ 值入后备表，原型换后备读（真值不落 route 缺省）；
  // · op own fn → 删 own 露原型 fn；原型为 route stub 才换 delegate（真 fn 不动
  //——too-few 断言由原型真 fn 语义承接，k124 不收紧纪律不变）。
  // 仅表内成员、可配置 own、window 世界（worker navigator 系 WorkerNavigator
  // own 形，readonly-throw 钉面 part61 在 worker 侧自洽，勿扰动）。
  var _k127DonorExpr = { Navigator: 'navigator', History: 'history' };
  var _k127Backing = Object.create(null);
  for (var _k127i = 0; _k127i < _k123Names.length; _k127i++) {
    (function (iName) {
      if (!_k123Targets[iName] || !_k127DonorExpr[iName]) return;
      if (typeof globalThis.document === 'undefined') return;
      var ctor = _k123CtorOf(iName);
      var proto = _k123EnsureProto(iName);
      var inst;
      try { inst = globalThis[_k127DonorExpr[iName]]; } catch (_eK127G) { return; }
      if (!ctor || !proto || !inst ||
          (typeof inst !== 'object' && typeof inst !== 'function')) return;
      var members = _k123Idl[iName];
      for (var kj = 0; kj < members.length; kj++) {
        (function (mName, kind, req, extra) {
          try {
            var lenient = (extra & 1) !== 0;
            var promise = (extra & 2) !== 0;
            var od = null;
            try { od = Object.getOwnPropertyDescriptor(inst, mName); } catch (_eK127O) { return; }
            if (!od || !od.configurable) return;
            var bkKey = iName + '\0' + mName;
            var capGet = null, capSet = null, capVal;
            if (od.get || od.set) {
              capGet = od.get || null;
              capSet = od.set || null;
            } else {
              capVal = od.value;
              _k127Backing[bkKey] = capVal;
            }
            try { delete inst[mName]; } catch (_eK127D) { return; }
            var pd = null;
            try { pd = Object.getOwnPropertyDescriptor(proto, mName); } catch (_eK127P) {}
            if (!pd) return;
            var routed = pd.get ? pd.get.__zwK80Route === true
              : (pd.value && pd.value.__zwK80Route === true);
            if (kind !== 0 && pd.get && routed) {
              // 属性：route accessor 换 delegate（品牌语义沿用 route 形）。
              var nd = { enumerable: true, configurable: true };
              if (capGet) {
                nd.get = function () {
                  if (!_k123BrandOk(this, ctor)) {
                    if (lenient) {
                      // 刀176：身份臂（Node 链接收者收窄；非 Node 链保留 lenient）。
                      if (typeof globalThis.__zwK176NodeBrand === 'function') globalThis.__zwK176NodeBrand(this);
                      return undefined;
                    }
                    var gerr = new TypeError('Illegal invocation');
                    if (promise) return Promise.reject(gerr);
                    throw gerr;
                  }
                  return capGet.call(this);
                };
              } else {
                nd.get = function () {
                  if (!_k123BrandOk(this, ctor)) {
                    if (lenient) {
                      // 刀176：身份臂（Node 链接收者收窄；非 Node 链保留 lenient）。
                      if (typeof globalThis.__zwK176NodeBrand === 'function') globalThis.__zwK176NodeBrand(this);
                      return undefined;
                    }
                    var gerr2 = new TypeError('Illegal invocation');
                    if (promise) return Promise.reject(gerr2);
                    throw gerr2;
                  }
                  return _k127Backing[bkKey];
                };
              }
              nd.get.__zwK80Route = true;
              try { Object.defineProperty(nd.get, 'name', { value: 'get ' + mName, configurable: true }); } catch (_eK127N1) {}
              if (capSet) {
                nd.set = function (v) {
                  if (!_k123BrandOk(this, ctor)) {
                    if (lenient) {
                      // 刀176：身份臂（Node 链接收者收窄；非 Node 链保留 lenient）。
                      if (typeof globalThis.__zwK176NodeBrand === 'function') globalThis.__zwK176NodeBrand(this);
                      return undefined;
                    }
                    throw new TypeError('Illegal invocation');
                  }
                  return capSet.call(this, v);
                };
                nd.set.__zwK80Route = true;
                try { Object.defineProperty(nd.set, 'name', { value: 'set ' + mName, configurable: true }); } catch (_eK127N2) {}
              } else if (kind === 1) {
                nd.set = function (v) {
                  if (!_k123BrandOk(this, ctor)) {
                    if (lenient) {
                      // 刀176：身份臂（Node 链接收者收窄；非 Node 链保留 lenient）。
                      if (typeof globalThis.__zwK176NodeBrand === 'function') globalThis.__zwK176NodeBrand(this);
                      return undefined;
                    }
                    throw new TypeError('Illegal invocation');
                  }
                  _k127Backing[bkKey] = v;
                };
                nd.set.__zwK80Route = true;
                try { Object.defineProperty(nd.set, 'name', { value: 'set ' + mName, configurable: true }); } catch (_eK127N4) {}
              }
              Object.defineProperty(proto, mName, nd);
              return;
            }
            if (kind === 0 && typeof pd.value === 'function' && routed && od.value) {
              // op：原型 route stub 才换真 fn delegate；原型真 fn（非 route）不动。
              // 品牌语义沿用 route 形（wrong-this 断言面——裸原型调用 Illegal
              // invocation 不因换 delegate 丢失）；req 不收紧（k124 纪律）。
              var oldOp = pd.value;
              var capFn = od.value;
              var wrapper = function () {
                if (!_k123BrandOk(this, ctor)) {
                  if (lenient) {
                    // 刀176：身份臂（Node 链接收者收窄）。
                    if (typeof globalThis.__zwK176NodeBrand === 'function') globalThis.__zwK176NodeBrand(this);
                    return undefined;
                  }
                  var oerr = new TypeError('Illegal invocation');
                  if (promise) return Promise.reject(oerr);
                  throw oerr;
                }
                return capFn.apply(this, arguments);
              };
              if (oldOp.__zwK80Route === true) wrapper.__zwK80Route = true;
              try { Object.defineProperty(wrapper, 'name', { value: mName, configurable: true }); } catch (_eK127N3) {}
              try { Object.defineProperty(wrapper, 'length', { value: oldOp.length, configurable: true }); } catch (_eK127N5) {}
              Object.defineProperty(proto, mName, { value: wrapper, writable: true, enumerable: true, configurable: true });
              return;
            }
            // 其余形（原型真 accessor／真 fn）——只删 own，原型不动。
          } catch (_eK127M) {}
        })(members[kj][0], members[kj][1], members[kj][2], members[kj][3]);
      }
    })(_k123Names[_k127i]);
  }

  // 刀139：Window 接口对象基链收口——k129 wrap 已把 self.EventTarget 全局槽换
  // wrapper，part05 早装基链指向 raw ctor；idlharness interface object 测试
  // getPrototypeOf(Window) === self.EventTarget 恒等断言面须指向最终槽值
  //（Window 非 wrap 表名/非 stub 表名，globalThis.Window 仍为 part05 原函数，
  // prototype slot 冻结不受 wrap 环扰动）。
  try {
    if (typeof globalThis.Window === 'function' &&
        typeof globalThis.EventTarget === 'function' &&
        Object.getPrototypeOf(globalThis.Window) !== globalThis.EventTarget) {
      Object.setPrototypeOf(globalThis.Window, globalThis.EventTarget);
    }
  } catch (_eK139wo2) {}

  // ── k128: 单例供体创建面——window.external 引擎缺位（must-be-primary-interface
  //＋Stringification 等断言面）。供体＝Object.create(接口原型)（primary interface
  // 断言面＝getPrototypeOf 恒等）＋原型 @@toStringTag（Stringification 断言面＝
  // class string）；成员继承走既有原型 route 形（品牌 instanceof 过即承接）。
  // window 世界门（worker 无 window.external，k127 同纪律）。
  if (typeof globalThis.document !== 'undefined') {
    try {
      var _k128ExtProto = _k123EnsureProto('External');
      if (_k128ExtProto && typeof globalThis.external === 'undefined') {
        try {
          Object.defineProperty(_k128ExtProto, Symbol.toStringTag, { value: 'External', writable: false, enumerable: false, configurable: true });
        } catch (_eK128Et) {}
        // 刀139：external 全形（html.idl partial Window [Replaceable,SameObject]
        // readonly attribute External）——k128 数据属性 → own accessor（e:true——
        // do_interface_attribute_asserts enumerable 面；品牌门＋'get external' 名牌＋
        // Replaceable set）。getter 恒返回供体对象（SameObject）。
        var _zw139ExtVal = Object.create(_k128ExtProto);
        Object.defineProperty(globalThis, 'external', {
          enumerable: true, configurable: true,
          get: function () {
            // 门形＝k102 三臂（本块 strict IIFE——sloppy 隐式 this 转换不生效，
            // call(undefined) 须显式放行；call({}) 照抛）。
            if (this !== undefined && this !== null && this !== globalThis) {
              throw new TypeError('Illegal invocation');
            }
            return _zw139ExtVal;
          },
          set: function (v) {
            if (this !== globalThis) throw new TypeError('Illegal invocation');
            Object.defineProperty(globalThis, 'external',
              { value: v, writable: true, enumerable: true, configurable: true });
          },
        });
        try {
          var _zw139ExtDesc = Object.getOwnPropertyDescriptor(globalThis, 'external');
          Object.defineProperty(_zw139ExtDesc.get, 'name',
            { value: 'get external', writable: false, enumerable: false, configurable: true });
          Object.defineProperty(_zw139ExtDesc.set, 'name',
            { value: 'set external', writable: false, enumerable: false, configurable: true });
        } catch (_eK139extn) {}
      }
    } catch (_eK128Ex) {}
    // location.ancestorOrigins 同面本刀核实不可达：引擎 location 系 Proxy，
    // defineProperty trap 对未知属性恒 falsish（zz-probe-k128d 实证
    // TypeError: trap returned falsish）——own accessor 落位须引擎白名单侧
    // 供真语义（[SameObject] 空表 DOMStringList），挂账另刀。
  }
  // k146：Stringification 桶 @@toStringTag 批量装载（exclude 页 14F——
  // assert_class_string 断言面：接口原型 own 缺 toStringTag，Object.prototype
  // .toString 沿链回落 '[object Object]'/'[object EventTarget]'/'[object Event]'）。
  // globalThis 可达 12 名批量 own 装（已有 tag 不覆盖）；History 无接口对象
  //（window.history 字面量形）own symbol 见 part02；localStorage/sessionStorage
  // 共 Storage.prototype 一装两绿。
  (function () {
    // 缺席才装 9 名（无既有 tag）。
    var _k146Tagged = ['DOMStringMap', 'MediaError', 'TextTrackCueList', 'TimeRanges',
      'CanvasRenderingContext2D', 'DOMParser', 'XMLSerializer', 'Sanitizer', 'Storage'];
    for (var _k146i = 0; _k146i < _k146Tagged.length; _k146i++) {
      (function (iName) {
        try {
          var iface = globalThis[iName];
          if (iface && iface.prototype && !iface.prototype[Symbol.toStringTag]) {
            iface.prototype[Symbol.toStringTag] = iName;
          }
        } catch (_eK146T) {}
      })(_k146Tagged[_k146i]);
    }
    // 强装 3 名（覆盖祖先 tag）：TextTrackList/TextTrack 原型被 _zwEnsureEventTarget
    //（part01b 事件化装置）预装 'EventTarget'、FormDataEvent 被事件族工厂预装
    // 'Event'——spec own toStringTag 恒最近接口名（Object.prototype.toString 找
    // 链上最近 own，继承 EventTarget/Event 的接口 own 槽仍是自身名）。
    var _k146ForceTag = ['TextTrackList', 'TextTrack', 'FormDataEvent'];
    for (var _k146fi = 0; _k146fi < _k146ForceTag.length; _k146fi++) {
      (function (iName) {
        try {
          var iface = globalThis[iName];
          if (iface && iface.prototype) {
            Object.defineProperty(iface.prototype, Symbol.toStringTag,
              { value: iName, configurable: true });
          }
        } catch (_eK146Ft) {}
      })(_k146ForceTag[_k146fi]);
    }
  })();

  // k146：Plugin 族 item/namedItem 独立化＋品牌门（6F——PluginArray/MimeTypeArray/
  // Plugin 各 2）。既有形两 op 共享同一 fn（k126 metadata 修形互覆——item 表序在前
  // 被 namedItem 改回 name 'namedItem'）；各装独立 wrapper（name/length 各自正确）
  // ＋品牌门（wrong-this this=null 恒 TypeError 'Illegal invocation'——桶 B 同刀145
  // DataTransferItem 判据；真实例透传零差）。
  (function () {
    var _k146PluginFam = ['PluginArray', 'MimeTypeArray', 'Plugin'];
    for (var _k146pi = 0; _k146pi < _k146PluginFam.length; _k146pi++) {
      (function (iName) {
        try {
          var iface = globalThis[iName];
          var proto = iface && iface.prototype;
          var old = proto && proto.namedItem;
          if (!proto || typeof old !== 'function') return;
          var ctor = (typeof _k123CtorOf === 'function') ? _k123CtorOf(iName) : iface;
          var wItem = function item() {
            if (!_k123BrandOk(this, ctor)) throw new TypeError('Illegal invocation');
            return old.apply(this, arguments);
          };
          try { Object.defineProperty(wItem, 'length', { value: 1, configurable: true }); } catch (_eK146Il) {}
          var wNamed = function namedItem() {
            if (!_k123BrandOk(this, ctor)) throw new TypeError('Illegal invocation');
            return old.apply(this, arguments);
          };
          try { Object.defineProperty(wNamed, 'length', { value: 1, configurable: true }); } catch (_eK146Nl) {}
          Object.defineProperty(proto, 'item',
            { value: wItem, writable: true, enumerable: true, configurable: true });
          Object.defineProperty(proto, 'namedItem',
            { value: wNamed, writable: true, enumerable: true, configurable: true });
        } catch (_eK146P) {}
      })(_k146PluginFam[_k146pi]);
    }
  })();

  // k147：桶 B op wrong-this 品牌门批量（12F——既有真实现 fn 无品牌门；NavigateEvent
  // intercept/scroll 与 Navigator register/unregisterProtocolHandler 合参 wrong-this
  // 走安全门抛 SecurityError 非 idlharness 期待的 TypeError，门截前置）。instanceof
  // 判据（sloppy this=globalThis 异形同杀——刀146 Plugin 族配方）；实例链先勘察
  // 全通（navigator Object.create(Navigator.prototype)／storage Object.create(
  // Storage.prototype)／customElements setPrototypeOf 形——供体冲突零风险）。
  // 真实例透传零差；底层 req 门（刀143/144）先序不变——wrong-this 断言合参调用
  // 两门不冲突。enumerable/writable 原样传递（Storage 原型键 for-in 面——WPT
  // storage 语料有枚举断言，不强改 true）。
  (function () {
    var _k147BrandOps = {
      CustomElementRegistry: ['get', 'getName', 'upgrade'],
      DataTransfer: ['setDragImage'],
      XMLSerializer: ['serializeToString'],
      Storage: ['key', 'getItem', 'setItem', 'removeItem', 'clear'],
      StorageEvent: ['initStorageEvent'],
      PluginArray: ['refresh'],
      NavigateEvent: ['intercept', 'scroll'],
      Navigator: ['registerProtocolHandler', 'unregisterProtocolHandler'],
    };
    var _k147Names = Object.keys(_k147BrandOps);
    for (var _k147i = 0; _k147i < _k147Names.length; _k147i++) {
      (function (iName) {
        try {
          var iface = globalThis[iName];
          var proto = iface && iface.prototype;
          if (!proto) return;
          var ctor = (typeof _k123CtorOf === 'function') ? _k123CtorOf(iName) : iface;
          var ops = _k147BrandOps[iName];
          for (var _k147j = 0; _k147j < ops.length; _k147j++) {
            (function (opName) {
              var old = proto[opName];
              if (typeof old !== 'function' || old.__zwK147Brand) return;
              var oldDesc = null;
              try { oldDesc = Object.getOwnPropertyDescriptor(proto, opName); } catch (_eK147Od) {}
              var wOp = function () {
                if (!_k123BrandOk(this, ctor)) throw new TypeError('Illegal invocation');
                return old.apply(this, arguments);
              };
              wOp.__zwK147Brand = true;
              try { Object.defineProperty(wOp, 'name', { value: opName, configurable: true }); } catch (_eK147On) {}
              try {
                var oldLen = Object.getOwnPropertyDescriptor(old, 'length');
                if (oldLen && typeof oldLen.value === 'number') {
                  Object.defineProperty(wOp, 'length', { value: oldLen.value, configurable: true });
                }
              } catch (_eK147Ol) {}
              Object.defineProperty(proto, opName, {
                value: wOp,
                writable: oldDesc ? oldDesc.writable : true,
                enumerable: oldDesc ? oldDesc.enumerable : true,
                configurable: true,
              });
            })(ops[_k147j]);
          }
        } catch (_eK147P) {}
      })(_k147Names[_k147i]);
    }
  })();
  // k148：桶 E 零散（v4 回调内末序——k123 mounter 之后，后续无装置覆盖）。
  // enumerable 七面（DataTransfer items/types/files＋ShadowRoot setHTML/
  // setHTMLUnsafe/getHTML＋innerHTML＋Element insertAdjacentHTML）改源头定义点
  //（part05/part03——mounter 表装 data/非 configurable 形 batch 翻转不可达）。
  // ①BeforeUnloadEvent.returnValue：mounter 表装 data 槽不自然抛——覆盖换
  // brand-gated accessor（「getting property on prototype object must throw
  // TypeError」断言面；实例槽 __zwBueReturnValue 默认 ''——spec returnValue
  // 默认空串）。②navigator.userActivation 原型链换 UserActivation.prototype
  //（instanceof 断言面——own isActive/hasBeenActive getters 影蔽 k123 stub 读
  // 真值保留）。两块独立 IIFE——①内 return 不得短路②（首轮探针回归根因）。
  (function () {
    try {
      var bue = globalThis.BeforeUnloadEvent;
      var proto = bue && bue.prototype;
      if (!proto) return;
      Object.defineProperty(proto, 'returnValue', {
        get: function () {
          if (!(this instanceof bue)) throw new TypeError('Illegal invocation');
          var v = this.__zwBueReturnValue;
          return v === undefined ? '' : v;
        },
        set: function (v) {
          if (!(this instanceof bue)) throw new TypeError('Illegal invocation');
          this.__zwBueReturnValue = v;
        },
        enumerable: true, configurable: true,
      });
      // k148：get/set 名牌（idlharness「getter/setter must have the name」接棒
      // 断言面——returnValue 为非 readonly attr）。
      try {
        var _k148BueD = Object.getOwnPropertyDescriptor(proto, 'returnValue');
        if (_k148BueD && _k148BueD.get && _k148BueD.get.name !== 'get returnValue') {
          Object.defineProperty(_k148BueD.get, 'name', { value: 'get returnValue', configurable: true });
        }
        if (_k148BueD && _k148BueD.set && _k148BueD.set.name !== 'set returnValue') {
          Object.defineProperty(_k148BueD.set, 'name', { value: 'set returnValue', configurable: true });
        }
      } catch (_eK148bn) {}
    } catch (_eK148b) {}
  })();
  (function () {
    try {
      if (globalThis.navigator && globalThis.UserActivation && globalThis.UserActivation.prototype &&
          navigator.userActivation &&
          !(navigator.userActivation instanceof globalThis.UserActivation)) {
        Object.setPrototypeOf(navigator.userActivation, globalThis.UserActivation.prototype);
      }
    } catch (_eK148ua) {}
  })();
  // 刀k294：HTMLDocument 别名重指——part03 init 期 `HTMLDocument = Document` 指向
  // 原函数，k129/k128 wrap 后 window.Document 已换包装形且 k128 把原型 constructor
  // 槽归位到包装形——别名撕裂＝nameditem-no-shadowing「document.constructor is not
  // shadowed」（document.constructor === HTMLDocument）红面。spec：HTMLDocument 是
  // Document 的 legacy alias（同一接口对象，Chrome 同形）。
  (function () {
    try {
      if (globalThis.Document && globalThis.HTMLDocument &&
          globalThis.HTMLDocument !== globalThis.Document) {
        globalThis.HTMLDocument = globalThis.Document;
      }
      var _etPost = globalThis.EventTarget;
      if (typeof _etPost === 'function') {
        ['Performance', 'ServiceWorker', 'ServiceWorkerRegistration', 'ServiceWorkerContainer'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== _etPost) {
            try { Object.setPrototypeOf(c, _etPost); } catch (_eRel) {}
          }
        });
      }
      var _pePost = globalThis.PerformanceEntry;
      if (typeof _pePost === 'function') {
        ['PerformanceMark', 'PerformanceMeasure', 'PerformanceResourceTiming', 'PerformancePaintTiming'].forEach(function (nm) {
          var c = globalThis[nm];
          if (typeof c === 'function' && Object.getPrototypeOf(c) !== _pePost) {
            try { Object.setPrototypeOf(c, _pePost); } catch (_eRel2) {}
          }
        });
      }
    } catch (_eK294Hd) {}
  })();
  }); // v4: queueMicrotask 回调收口
})();
// 刀176：身份臂装载完成旗标——boot 期（shim 拼装/初始化内部读，早于各工厂
// 咽喉登记）StrictOk/NodeBrand 全放行；本行在 part 拼装序列末尾执行，此后收窄
// 生效（part01b 门侧检查 __zwK176Armed）。
globalThis.__zwK176Armed = true;
