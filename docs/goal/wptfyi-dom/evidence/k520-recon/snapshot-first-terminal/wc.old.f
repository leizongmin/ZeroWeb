custom-elements/CustomElementRegistry-constructor-and-callbacks-are-held-strongly.html :: adoptedCallback
custom-elements/CustomElementRegistry-constructor-and-callbacks-are-held-strongly.html :: attributeChangedCallback
custom-elements/CustomElementRegistry-constructor-and-callbacks-are-held-strongly.html :: connectedCallback
custom-elements/CustomElementRegistry-constructor-and-callbacks-are-held-strongly.html :: disconnectedCallback
custom-elements/CustomElementRegistry-getName.html :: customElements.getName must throw when the element interface is not a constructor
custom-elements/CustomElementRegistry-getName.html :: customElements.getName returns the name of the entry with the given constructor when there is a matching entry.
custom-elements/Document-createElementNS-customized-builtins.html :: builtin: document.createElementNS should create custom elements with prefixes.
custom-elements/Document-createElementNS-customized-builtins.html :: document.createElementNS()'s third argument is to be ignored when it's a string
custom-elements/Document-createElementNS-prefix-timing.html :: Autonomous custom element prefix is set after constructor returns
custom-elements/Document-createElementNS-prefix-timing.html :: Nested createElementNS calls do not corrupt prefix state
custom-elements/Document-createElementNS-prefix-timing.html :: Reentrant construction does not leak prefix between instances
custom-elements/HTMLElement-constructor-customized-builtins.html :: HTMLElement constructor must not get .prototype until it finishes its extends sanity checks, calling proxy constructor directly
custom-elements/HTMLElement-constructor-customized-builtins.html :: HTMLElement constructor must not get .prototype until it finishes its extends sanity checks, calling via Reflect
custom-elements/HTMLElement-constructor.html :: HTMLElement constructor must infer the tag name from the element interface
custom-elements/HTMLElement-constructor.html :: HTMLElement constructor must not get .prototype until it finishes its registration  sanity checks, calling via Reflect
custom-elements/HTMLElement-constructor.html :: HTMLElement constructor must only get .prototype once, calling proxy constructor via Reflect with no inheritance
custom-elements/attribute-changed-callback.html :: Mutating attributeChangedCallback after calling customElements.define must not affect the callback being invoked
custom-elements/attribute-changed-callback.html :: Mutating observedAttributes after calling customElements.define must not affect the set of attributes for which attributedChangedCallback is invoked
custom-elements/attribute-changed-callback.html :: attributedChangedCallback must be enqueued for attributes specified in a non-Array iterable observedAttributes
custom-elements/connected-callback-before-insertion-steps.html :: Inserting an open details element into a group with another open one calls connectedCallback before attributeChangedCallback
custom-elements/cross-realm-callback-report-exception.html :: adoptedCallback
custom-elements/cross-realm-callback-report-exception.html :: attributeChangedCallback
custom-elements/cross-realm-callback-report-exception.html :: connectedCallback
custom-elements/cross-realm-callback-report-exception.html :: disconnectedCallback
custom-elements/customized-built-in-constructor-exceptions.html :: Appending children in customized built-in constructor should work
custom-elements/customized-built-in-constructor-exceptions.html :: Make sure customized <input> element that sets attributes doesnt crash
custom-elements/element-internals-aria-element-reflection-shadow-including-root.tentative.html :: ARIA element reflection on ElementInternals returns an element in the custom element's own shadow tree
custom-elements/element-internals-aria-element-reflection-shadow-including-root.tentative.html :: ariaActiveDescendantElement on ElementInternals of a disconnected element
custom-elements/element-internals-aria-element-reflection-shadow-including-root.tentative.html :: ariaActiveDescendantElement on ElementInternals returns an element in another shadow tree in the same document
custom-elements/element-internals-aria-element-reflection.html :: Present but empty aria-labelledby content attribute on host element overrides a valid ariaLabelledByElements set on ElementInternals
custom-elements/element-internals-aria-element-reflection.html :: Whitespace-only aria-labelledby content attribute on host element overrides a valid ariaLabelledByElements set on ElementInternals
custom-elements/form-associated/ElementInternals-setValidity-normalize-newlines.html :: setValidity() should normalize newlines with another validity flag set
custom-elements/form-associated/ElementInternals-setValidity-normalize-newlines.html :: setValidity() should normalize newlines with the customError flag set
custom-elements/form-associated/ElementInternals-submit-behavior.tentative.html :: Styling via :default selector applies to custom submit button
custom-elements/form-associated/ElementInternals-target-element-is-held-strongly.html :: Target element of ElementsInternals is held strongly and doesn't get GCed if there are no other references
custom-elements/form-associated/fieldset-elements-during-construction.html :: Form associated custom element isn't a fieldset listed element until fully custom
custom-elements/form-associated/form-associated-callback-form-attribute-removal.html :: Removing an element containing the first of two forms with the ID a form attribute refers to calls formAssociatedCallback once, with the second form
custom-elements/form-associated/form-associated-callback-form-attribute-removal.html :: Removing the first of two forms with the ID a form attribute refers to calls formAssociatedCallback once, with the second form
custom-elements/form-associated/form-associated-callback-order.html :: Inserting a control into a form calls connectedCallback before formAssociatedCallback
custom-elements/form-associated/form-associated-callback-order.html :: Inserting a control with a form attribute calls connectedCallback before formAssociatedCallback
custom-elements/form-associated/form-associated-callback-order.html :: Removing a control from a form calls disconnectedCallback before formAssociatedCallback
custom-elements/form-associated/form-associated-callback-order.html :: Removing a control with a form attribute calls disconnectedCallback before formAssociatedCallback
custom-elements/form-associated/form-associated-callback-order.html :: Removing a custom element containing a control from a form calls the control's callbacks after the custom element's
custom-elements/form-associated/form-associated-callback-order.html :: Removing an element containing two controls from a form calls each control's callbacks in tree order
custom-elements/form-associated/form-disabled-legend.html :: Changing the first legend updates the disabled state of a custom element
custom-elements/form-associated/form-upgrade-reactions.html :: Connected upgrade, disabled by attribute
custom-elements/form-associated/form-upgrade-reactions.html :: Connected upgrade, disabled by fieldset
custom-elements/form-associated/form-upgrade-reactions.html :: Connected upgrade, enabled
custom-elements/form-associated/upgrade-pseudo-class-invalidation.html :: Style invalidation after upgrade works when constructor initializes validation cache and flushes style
custom-elements/form-associated/upgrade-pseudo-class-invalidation.html :: Upgrading a connected form-associated custom element inside a shadow tree invalidates :valid and :enabled
custom-elements/form-associated/upgrade-pseudo-class-invalidation.html :: Upgrading connected elements invalidates :valid, :enabled, and :has(), while non-form custom elements stay unaffected
custom-elements/form-associated/upgrade-pseudo-class-invalidation.html :: Upgrading inside a disabled fieldset, datalist, or with readonly invalidates :disabled and :enabled without matching :invalid when barred
custom-elements/htmlconstructor/newtarget-customized-builtins.html :: HTMLParagraphElement constructor must not get .prototype until it finishes its extends sanity checks, calling proxy constructor directly
custom-elements/htmlconstructor/newtarget-customized-builtins.html :: HTMLParagraphElement constructor must not get .prototype until it finishes its extends sanity checks, calling via Reflect
custom-elements/many-slots-crash.html :: custom-elements/many-slots-crash.html
custom-elements/microtasks-and-constructors.html :: Microtasks evaluate immediately when the stack is empty inside the parser, causing the checks on no attributes to fail
custom-elements/overwritten-customElements-global.html :: Custom elements can still be constructed after `window.customElements` is deleted.
custom-elements/overwritten-customElements-global.html :: Custom elements can still be constructed after `window.customElements` is overwritten.
custom-elements/overwritten-customElements-global.html :: Custom elements can still be created after `window.customElements` is deleted.
custom-elements/overwritten-customElements-global.html :: Custom elements can still be created after `window.customElements` is overwritten.
custom-elements/parser/parser-constructs-custom-element-synchronously.html :: HTML parser must only append nodes that appear before a custom element before instantiating the custom element
custom-elements/parser/parser-sets-attributes-after-autonomous-constructor.html :: An empty class attribute: parser attribute mutation records on an autonomous custom element without observedAttributes
custom-elements/parser/parser-sets-attributes-after-autonomous-constructor.html :: Non-empty, empty, and duplicate attributes: parser attribute mutation records on an autonomous custom element without observedAttributes
custom-elements/parser/parser-sets-attributes-after-built-in-html-script-constructor.html :: <html is=...> overwrites constructor-set attribute observably
custom-elements/parser/parser-sets-attributes-after-built-in-html-script-constructor.html :: <html is=...> sets attributes observably after synchronous custom element constructor
custom-elements/parser/parser-sets-attributes-after-built-in-html-script-constructor.html :: <script is=...> sets attributes observably after synchronous custom element constructor
custom-elements/parser/parser-sets-attributes-and-children.html :: HTML parser must enqueue attributeChanged reactions
custom-elements/parser/parser-sets-attributes-and-children.html :: HTML parser must set the attributes or append children before calling constructor
custom-elements/parser/parser-sets-attributes-and-children.html :: HTML parser should call connectedCallback before appending child nodes.
custom-elements/parser/parser-uses-registry-of-owner-document.html :: HTML parser must not instantiate custom elements inside template elements
custom-elements/parser/parser-uses-registry-of-owner-document.html :: HTML parser must use the registry of window.document in a document created by XMLHttpRequest
custom-elements/parser/serializing-html-fragments-customized-builtins.html :: "is" value should be serialized even for an undefined element
custom-elements/parser/zz-k467r5-upgrade-probe.html :: probe2: proto is main HTMLElement.prototype
custom-elements/parser/zz-k467r5-upgrade-probe.html :: probe3: direct child proto is main HTMLElement.prototype
custom-elements/parser/zz-k467r5-upgrade-probe.html :: probe4: which innerHTML setter is installed on body
custom-elements/parser/zz-k467r5-upgrade-probe.html :: probe: armA window iface identity (P=armA, F=armB)
custom-elements/parser/zz-k467r5-upgrade-probe.html :: probe: proto is main HTMLElement.prototype
custom-elements/parser/zz-k467r5-upgrade-probe.html :: probe: proto is w2.HTMLElement.prototype (bake-only face)
custom-elements/perform-microtask-checkpoint-before-construction.html :: HTML parser must perform a microtask checkpoint before constructing a custom element
custom-elements/perform-microtask-checkpoint-before-construction.html :: HTML parser must perform a microtask checkpoint before constructing a custom element during the adoption agency algorithm
custom-elements/range-and-constructors.html :: Range.cloneContents should invoke constructor in tree order
custom-elements/range-and-constructors.html :: Range.extractContents should invoke constructor in tree order
custom-elements/reaction-enqueued-after-nested-reactions-customized-builtins.html :: attributeChangedCallback runs for an attribute set without [CEReactions] after a nested reaction on the same element
custom-elements/reaction-order-with-nested-reactions.html :: Reactions pending before a nested invocation run before ones it enqueues
custom-elements/reactions/HTMLOptionElement.html :: selected on HTMLOptionElement must enqueue connectedCallback when cloning a custom element into selectedcontent
custom-elements/reactions/HTMLOptionsCollection.html :: selectedIndex on HTMLOptionsCollection must enqueue connectedCallback when cloning a custom element into selectedcontent
custom-elements/reactions/HTMLSelectElement.html :: selectedIndex on HTMLSelectElement must enqueue connectedCallback when cloning a custom element into selectedcontent
custom-elements/reactions/HTMLSelectElement.html :: value on HTMLSelectElement must enqueue connectedCallback when cloning a custom element into selectedcontent
custom-elements/registries/Document-createElement.html :: createElement on a non-HTML document should still handle registries correctly
custom-elements/registries/Element-customElementRegistry-exceptions.html :: customElementRegistry on a failed custom element created by parser should return the specified custom regsitry
custom-elements/registries/Element-customElementRegistry.html :: customElementRegistry on a clone of a declarative shadow tree with shadowrootcustomelementregistry should return the global registry after getting inserted into a document
custom-elements/registries/Element-innerHTML.html :: insertAdjacentHTML should use the element's registry even when the registry is null
custom-elements/registries/ShadowRoot-init-customElementRegistry.html :: A ShadowRoot attached in a document without a browsing context should use the scoped registry if explicitly specified in attachShadow
custom-elements/registries/constructor-reentry-with-different-definition.html :: Re-entry via direct constructor call after calling super()
custom-elements/registries/constructor-reentry-with-different-definition.html :: Re-entry via direct constructor call before calling super()
custom-elements/registries/per-document.html :: Navigating from the initial about:blank must replace window.customElements
custom-elements/registries/scoped-custom-element-registry-customelementregistry-attribute-keep-null.html :: A non-empty customelementregistry value has boolean attribute semantics
custom-elements/registries/scoped-custom-element-registry-customelementregistry-attribute-keep-null.html :: Adoption preserves a parser-created intentionally null registry subtree
custom-elements/registries/scoped-custom-element-registry-customelementregistry-attribute-keep-null.html :: Adoption resolves an unflagged null registry from the destination document
custom-elements/registries/scoped-custom-element-registry-customelementregistry-attribute-keep-null.html :: An element initialized after parsing no longer keeps a null registry
custom-elements/registries/scoped-custom-element-registry-customelementregistry-attribute-keep-null.html :: Changing the attribute after parsing does not change the established registry boundary
custom-elements/registries/scoped-custom-element-registry-customelementregistry-attribute-keep-null.html :: Importing does not apply a fallback registry to an intentionally null registry subtree
custom-elements/registries/scoped-custom-element-registry-customelementregistry-attribute-keep-null.html :: Importing with an explicit registry leaves an intentionally null registry subtree to initialize()
custom-elements/registries/scoped-custom-element-registry-customelementregistry-attribute-keep-null.html :: Initial parse: a non-empty customelementregistry value has boolean semantics
custom-elements/registries/scoped-custom-element-registry-customelementregistry-attribute-keep-null.html :: htmlCustomElementRegistry reflects as a string
custom-elements/registries/scoped-custom-element-registry-customelementregistry-attribute.html :: Initial parse: global registry define only upgrades elements without customelementregistry
custom-elements/registries/scoped-registry-append.html :: Global registry element should gain effective global registry of scoped registry from its parent upon adoption.
custom-elements/registries/scoped-registry-append.html :: Null registry element should gain effective global registry of scoped registry from its parent upon adoption.
custom-elements/registries/scoped-registry-define-upgrade-criteria.html :: Adding definition to scoped registry affects associated shadow roots in other frame trees
custom-elements/registries/scoped-registry-define-upgrade-order.html :: Upgrade in association order across documents, then tree order in each document
custom-elements/registries/scoped-registry-define-upgrade-order.html :: Upgrade order is affected by shadow tree adoption across documents
custom-elements/registries/scoped-registry-initialize-upgrades.html :: Document: CustomElementRegistry.prototype.initialize should upgrade elements in tree order
custom-elements/registries/scoped-registry-initialize.html :: Document: customElementRegistry of an element created after calling CustomElementRegistry.prototype.initialize should return the registry
custom-elements/registries/valid-custom-element-names.html :: attachShadow() succeeds for a valid custom element name
custom-elements/shadow-descendant-lifecycle-order.html :: A failed upgrade does not skip shadow descendants or following siblings
custom-elements/shadow-descendant-lifecycle-order.html :: Upgrade, connection, removal, and adoption visit closed and nested shadow trees before light children
custom-elements/zz-k474-canvas-probe.html :: zzk474 canvas innerHTML opt-in semantics
custom-elements/zz-k474-canvas-probe.html :: zzk474 canvas standalone innerHTML set
html/semantics/scripting-1/the-template-element/additions-to-serializing-xhtml-documents/outerhtml.html :: Template contents should be serialized instead of template element if serializing template element
html/semantics/scripting-1/the-template-element/additions-to-serializing-xhtml-documents/outerhtml.html :: Template contents should be serialized instead of template element if serializing template element. Test nested template
html/semantics/scripting-1/the-template-element/additions-to-serializing-xhtml-documents/outerhtml.html :: Template contents should be serialized instead of template element if serializing template element. Test serializing whole document
html/semantics/scripting-1/the-template-element/serializing-html-templates/outerhtml.html :: Template contents should be serialized instead of template element if serializing template element. Test serializing whole document
html/semantics/scripting-1/the-template-element/template-element/template-as-a-descendant.html :: Template element as a descendant of the FRAMESET element. Template element is  appended by appendChild()
html/semantics/scripting-1/the-template-element/template-element/template-as-a-descendant.html :: Template element as an indirect descendant of the FRAMESET element. Template element is  appended by appendChild()
html/semantics/scripting-1/the-template-element/template-element/template-descendant-frameset.html :: Template element as a descendant of the frameset element. Test template element appended to frameset by appendChild()
html/semantics/scripting-1/the-template-element/template-for/chained-streaming-templates-with-custom-element.html :: Chained streaming templates and OwnerDocument
html/semantics/scripting-1/the-template-element/template-for/stream-append-positional-pseudo-class-invalidation.html :: Positional pseudo-class invalidation when streaming <template for>
html/semantics/scripting-1/the-template-element/template-for/stream-head-scope.html :: streamHTMLUnsafe on documentElement allows template in body to patch head
html/semantics/scripting-1/the-template-element/template-for/stream-head-scope.html :: streamPrependHTMLUnsafe targeting body does not patch markers in head
html/semantics/scripting-1/the-template-element/template-for/stream-head-scope.html :: streamPrependHTMLUnsafe targeting body patches markers in body without touching head
html/semantics/scripting-1/the-template-element/template-for/template-for-adoption-agency-moved-target.html :: adoption agency does not re-insert an element into the patch target it contains
html/semantics/scripting-1/the-template-element/template-for/template-for-body-scope.html :: A body element that is not the document's body does not redirect the scope to its parent
html/semantics/scripting-1/the-template-element/template-for/template-for-body-scope.html :: innerHTML on a detached body patches markers within the fragment
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: Moving scope to a third document during the removal loop keeps guarding scope's original node document
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.close() on scope's node document throws InvalidStateError in pagehide when patch target moved to another document
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.close() throws InvalidStateError on both parser and target Documents in attributeChangedCallback inside cross-document <template for>
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.close() throws InvalidStateError on both parser and target Documents in constructor inside cross-document <template for>
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.close() throws InvalidStateError on scope's node document (and not the initial document) during streamAppendHTMLUnsafe() after cross-document move
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.open() on scope's node document throws InvalidStateError in pagehide when patch target moved to another document
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.open() throws InvalidStateError on both parser and target Documents in attributeChangedCallback inside cross-document <template for>
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.open() throws InvalidStateError on both parser and target Documents in constructor inside cross-document <template for>
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.open() throws InvalidStateError on scope's node document (and not the initial document) during streamAppendHTMLUnsafe() after cross-document move
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.write() on scope's node document throws InvalidStateError in pagehide when patch target moved to another document
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.write() throws InvalidStateError on both parser and target Documents in attributeChangedCallback inside cross-document <template for>
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.write() throws InvalidStateError on both parser and target Documents in constructor inside cross-document <template for>
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.write() throws InvalidStateError on scope's node document (and not the initial document) during streamAppendHTMLUnsafe() after cross-document move
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.writeln() on scope's node document throws InvalidStateError in pagehide when patch target moved to another document
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.writeln() throws InvalidStateError on both parser and target Documents in attributeChangedCallback inside cross-document <template for>
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.writeln() throws InvalidStateError on both parser and target Documents in constructor inside cross-document <template for>
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-dynamic-markup-insertion.html :: document.writeln() throws InvalidStateError on scope's node document (and not the initial document) during streamAppendHTMLUnsafe() after cross-document move
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-pagehide-parser-document.html :: Moving scope to a third document during the removal loop keeps guarding the parser's Document and scope's original node document
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-pagehide-parser-document.html :: document.close() on parser's Document throws InvalidStateError in pagehide when patch target moved to another document
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-pagehide-parser-document.html :: document.open() on parser's Document throws InvalidStateError in pagehide when patch target moved to another document
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-pagehide-parser-document.html :: document.write() on parser's Document throws InvalidStateError in pagehide when patch target moved to another document
html/semantics/scripting-1/the-template-element/template-for/template-for-cross-document-pagehide-parser-document.html :: document.writeln() on parser's Document throws InvalidStateError in pagehide when patch target moved to another document
html/semantics/scripting-1/the-template-element/template-for/template-for-duplicate-scope-and-mutations.html :: Out-of-scope marker with duplicate name does not shadow an in-scope marker
html/semantics/scripting-1/the-template-element/template-for/template-for-eof.html :: EOF should finalize patching
html/semantics/scripting-1/the-template-element/template-for/template-for-foster-parenting.html :: Foster parenting out of a tr inside <template for> keeps content in the target (iframe)
html/semantics/scripting-1/the-template-element/template-for/template-for-foster-parenting.html :: Foster parenting out of a tr inside <template for> keeps content in the target (innerHTML)
html/semantics/scripting-1/the-template-element/template-for/template-for-html-setters.html :: Setter afterHTMLUnsafe should patch targets inside the fragment
html/semantics/scripting-1/the-template-element/template-for/template-for-html-setters.html :: Setter appendHTMLUnsafe should patch targets inside the fragment
html/semantics/scripting-1/the-template-element/template-for/template-for-html-setters.html :: Setter beforeHTMLUnsafe should patch targets inside the fragment
html/semantics/scripting-1/the-template-element/template-for/template-for-html-setters.html :: Setter innerHTML should patch targets inside the fragment
html/semantics/scripting-1/the-template-element/template-for/template-for-html-setters.html :: Setter insertAdjacentHTML should patch targets inside the fragment
html/semantics/scripting-1/the-template-element/template-for/template-for-html-setters.html :: Setter outerHTML should patch targets inside the fragment
html/semantics/scripting-1/the-template-element/template-for/template-for-html-setters.html :: Setter prependHTMLUnsafe should patch targets inside the fragment
html/semantics/scripting-1/the-template-element/template-for/template-for-html-setters.html :: Setter replaceWithHTMLUnsafe should patch targets inside the fragment
html/semantics/scripting-1/the-template-element/template-for/template-for-html-setters.html :: Setter setHTMLUnsafe should patch targets inside the fragment
html/semantics/scripting-1/the-template-element/template-for/template-for-insert-adjacent-html.html :: afterbegin patches a marker inside the inserted fragment
html/semantics/scripting-1/the-template-element/template-for/template-for-insert-adjacent-html.html :: beforeend patches a marker inside the inserted fragment
html/semantics/scripting-1/the-template-element/template-for/template-for-invokes-pagehide-with-end.html :: Patching only removes elements that were present when patching is prepared (with <?end>)
html/semantics/scripting-1/the-template-element/template-for/template-for-invokes-pagehide-without-end.html :: Patching only removes elements that were present when patching is prepared
html/semantics/scripting-1/the-template-element/template-for/template-for-malformed-marker.html :: Duplicate name pseudo-attribute matches neither name
html/semantics/scripting-1/the-template-element/template-for/template-for-malformed-marker.html :: Duplicate name pseudo-attribute on <?start> matches nothing
html/semantics/scripting-1/the-template-element/template-for/template-for-malformed-marker.html :: Junk after a well-formed pseudo-attribute invalidates the marker
html/semantics/scripting-1/the-template-element/template-for/template-for-malformed-marker.html :: Junk before a well-formed pseudo-attribute invalidates the marker
html/semantics/scripting-1/the-template-element/template-for/template-for-malformed-marker.html :: Malformed markers don't match in a fragment parser either
html/semantics/scripting-1/the-template-element/template-for/template-for-malformed-marker.html :: Pseudo-attributes without whitespace between them invalidate the marker
html/semantics/scripting-1/the-template-element/template-for/template-for-marker-malformed-attributes.html :: A pseudo-attribute whose name is not an XML Name makes the whole data an error
html/semantics/scripting-1/the-template-element/template-for/template-for-marker-malformed-attributes.html :: Markers whose data doesn't match the pseudo-attribute grammar have no name
html/semantics/scripting-1/the-template-element/template-for/template-for-move-cross-document.html :: Moving the target to another document while appending redirects parser output there
html/semantics/scripting-1/the-template-element/template-for/template-for-move-start-while-appending.html :: HTML partial updates - move <?start> while appending has no effect
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Multiple templates for same marker - stream 
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Multiple templates for same marker - stream with 2 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Multiple templates for same marker - stream with 4 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - contextualFragment 
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - contextualFragment with 2 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - contextualFragment with 4 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - iframe 
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - iframe with 2 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - iframe with 4 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - innerHTML 
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - innerHTML with 2 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - innerHTML with 4 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - parse 
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - parse with 2 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - parse with 4 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - stream 
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - stream with 2 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - stream with 4 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - template 
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - template with 2 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-multiple-cases.html :: Unclosed element in template content with only start - template with 4 chunks
html/semantics/scripting-1/the-template-element/template-for/template-for-mutation-records.html :: HTML partial updates - mutation records for removal
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace-customized-builtin.html :: Customized built-in <template for> does not patch, but one with an undefined 'is' value does (document parsing)
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace-customized-builtin.html :: Customized built-in <template for> does not patch, but one with an undefined 'is' value does (fragment parsing)
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: <font> without color, face, or size inside SVG <template for> stays SVG; <font> with them is ignored
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: <template for> content gets the SVG or MathML namespace of its patch target, with foreign tag and attribute adjustments
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: <template for> does not allow patching into MathML <annotation-xml> or MathML text integration points
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: <template for> does not allow patching into open or fragment-context MathML <annotation-xml>
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: <template for> targeting an element in another namespace parses its content as HTML
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: <template for> with no matching marker keeps HTML content, and fragment <template for> gets the SVG namespace of its patch target
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: Breakout inside SVG <template for> with a <?start>/<?end> range ignores the breakout tag and removes both markers
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: Breakout inside a MathML text integration point in MathML <template for> stops at that element
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: Breakout stops at <foreignObject> and restores table mode when ignored in SVG <template for>
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: Direct-child CDATA sections inside <template for> follow target parser namespace
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: HTML breakout tags inside SVG and MathML <template for> are ignored without aborting patching
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: Ignored breakout tags inside SVG <template for> do not close open foreign elements
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: SVG <template for> parses <style> as foreign SVG <style> rather than HTML raw text
html/semantics/scripting-1/the-template-element/template-for/template-for-namespace.html :: Stray end tags and unclosed foreign elements inside <template for> stop at the <template> boundary
html/semantics/scripting-1/the-template-element/template-for/template-for-navigateerror-dynamic-markup-insertion.html :: Removing an iframe with an ongoing navigation fires navigateerror synchronously
html/semantics/scripting-1/the-template-element/template-for/template-for-nested-patch.html :: Nested <template for> patches via the shared target (iframe)
html/semantics/scripting-1/the-template-element/template-for/template-for-nested-patch.html :: Nested <template for> patches via the shared target (innerHTML)
html/semantics/scripting-1/the-template-element/template-for/template-for-nested-patch.html :: Nested <template for> patches via the shared target (stream)
html/semantics/scripting-1/the-template-element/template-for/template-for-only-html-001.html :: HTML partial updates: template with contentmethod does not work in XHTML
html/semantics/scripting-1/the-template-element/template-for/template-for-pagehide-dynamic-markup-insertion.html :: document.close() in pagehide throws InvalidStateError during prepare content patching (via document.write)
html/semantics/scripting-1/the-template-element/template-for/template-for-pagehide-dynamic-markup-insertion.html :: document.close() in pagehide throws InvalidStateError during prepare content patching (via streamAppendHTMLUnsafe)
html/semantics/scripting-1/the-template-element/template-for/template-for-pagehide-dynamic-markup-insertion.html :: document.open() in pagehide throws InvalidStateError during prepare content patching (via document.write)
html/semantics/scripting-1/the-template-element/template-for/template-for-pagehide-dynamic-markup-insertion.html :: document.open() in pagehide throws InvalidStateError during prepare content patching (via streamAppendHTMLUnsafe)
html/semantics/scripting-1/the-template-element/template-for/template-for-pagehide-dynamic-markup-insertion.html :: document.write() in pagehide throws InvalidStateError during prepare content patching (via document.write)
html/semantics/scripting-1/the-template-element/template-for/template-for-pagehide-dynamic-markup-insertion.html :: document.write() in pagehide throws InvalidStateError during prepare content patching (via streamAppendHTMLUnsafe)
html/semantics/scripting-1/the-template-element/template-for/template-for-pagehide-dynamic-markup-insertion.html :: document.writeln() in pagehide throws InvalidStateError during prepare content patching (via document.write)
html/semantics/scripting-1/the-template-element/template-for/template-for-pagehide-dynamic-markup-insertion.html :: document.writeln() in pagehide throws InvalidStateError during prepare content patching (via streamAppendHTMLUnsafe)
html/semantics/scripting-1/the-template-element/template-for/template-for-sanitizer-config.html :: setHTML: comments: false with processingInstructions allowing the marker patches
html/semantics/scripting-1/the-template-element/template-for/template-for-sanitizer-config.html :: setHTMLUnsafe: allow-lists that keep template and for still patch
html/semantics/scripting-1/the-template-element/template-for/template-for-sanitizer-config.html :: setHTMLUnsafe: comments: false keeps markers and patches
html/semantics/scripting-1/the-template-element/template-for/template-for-sanitizer-config.html :: setHTMLUnsafe: comments: false with processingInstructions allowing the marker patches
html/semantics/scripting-1/the-template-element/template-for/template-for-sanitizer-config.html :: setHTMLUnsafe: removeAttributes for an attribute inside the template still patches
html/semantics/scripting-1/the-template-element/template-for/template-for-sanitizer-config.html :: setHTMLUnsafe: removeElements for an element inside the template still patches
html/semantics/scripting-1/the-template-element/template-for/template-for-sanitizer-config.html :: setHTMLUnsafe: replaceWithChildrenElements for an element inside the template still patches
html/semantics/scripting-1/the-template-element/template-for/template-for-sanitizer-config.html :: setHTMLUnsafe: text around a removed element merges into one text node
html/semantics/scripting-1/the-template-element/template-for/template-for-scoped-custom-element-registry.html :: Patched element inside a declarative shadow root with a null registry is not upgraded by the global registry
html/semantics/scripting-1/the-template-element/template-for/template-for-scoped-custom-element-registry.html :: setHTMLUnsafe on a shadow root with a scoped registry: patched element uses the scoped registry
html/semantics/scripting-1/the-template-element/template-for/template-for-scoped-custom-element-registry.html :: setHTMLUnsafe on a shadow root with an empty scoped registry: patched element is not upgraded by the global registry
html/semantics/scripting-1/the-template-element/template-for/template-for-shadowrootmode-not-attached.html :: DOMParser (declarative shadow roots disallowed): patches
html/semantics/scripting-1/the-template-element/template-for/template-for-shadowrootmode-not-attached.html :: setHTMLUnsafe with a host replaced with its children: patches
html/semantics/scripting-1/the-template-element/template-for/template-for-shadowrootmode-not-attached.html :: setHTMLUnsafe with a host that can't have a shadow root: patches
html/semantics/scripting-1/the-template-element/template-for/template-for-shadowrootmode-not-attached.html :: setHTMLUnsafe with the root as host: patches
html/semantics/scripting-1/the-template-element/template-for/template-for-unclosed-content.html :: Unclosed element in <template for> with <?marker> still removes markers (DOMParser)
html/semantics/scripting-1/the-template-element/template-for/template-for-unclosed-content.html :: Unclosed element in <template for> with <?start>/<?end> still removes markers (DOMParser)
shadow-dom/Document-prototype-adoptNode.html :: adoptNode on a shadow root in closed mode must throw a HierarchyRequestError
shadow-dom/Document-prototype-adoptNode.html :: adoptNode on a shadow root in open mode must throw a HierarchyRequestError
shadow-dom/Extensions-to-Event-Interface.html :: The event must not propagate out of closed mode shadow tree of the target but must propagate out of inner shadow trees when the scoped flag is set
shadow-dom/Extensions-to-Event-Interface.html :: The event must not propagate out of open mode shadow tree of the target but must propagate out of inner shadow trees when the scoped flag is set
shadow-dom/ShadowRoot-interface.html :: ShadowRoot.styleSheets must return a StyleSheetList sequence containing the shadow root style sheets when shadow root is closed.
shadow-dom/ShadowRoot-interface.html :: ShadowRoot.styleSheets must return a StyleSheetList sequence containing the shadow root style sheets when shadow root is open.
shadow-dom/Slottable-mixin.html :: assignedSlot must return null when the assigned slot element is inside a closed shadow tree
shadow-dom/declarative/declarative-after-attachshadow.html :: Declarative Shadow DOM: declarative shadow should fail if attachShadow() already called
shadow-dom/declarative/declarative-shadow-dom-basic.html :: Declarative Shadow DOM: template containing a template containing declarative shadow root
shadow-dom/declarative/declarative-shadow-dom-opt-in.html :: DOMParser (includeShadowRoots is historical)
shadow-dom/declarative/declarative-shadow-dom-opt-in.html :: XMLHttpRequest cloned document document.open() does not enable declarative shadow DOM when it is previously disabled
shadow-dom/declarative/declarative-shadow-dom-opt-in.html :: XMLHttpRequest document.open() does not enable declarative shadow DOM when it is previously disabled
shadow-dom/declarative/declarative-shadow-dom-opt-in.html :: document.open() of a document created with parseHTMLUnsafe keeps declarative shadow DOM opt-in
shadow-dom/declarative/declarative-shadow-dom-opt-in.html :: document.write allowed from synchronous script loaded from main document
shadow-dom/declarative/declarative-shadow-dom-opt-in.html :: iframe
shadow-dom/declarative/declarative-shadow-dom-opt-in.html :: iframe, no sandbox
shadow-dom/declarative/declarative-shadow-dom-opt-in.html :: innerHTML on a <canvas>
shadow-dom/declarative/declarative-shadow-dom-slot-assignment-serialization.html :: shadowrootslotassignment=manual is serialized and appears before shadowrootclonable and shadowrootserializable
shadow-dom/declarative/declarative-shadow-dom-slot-assignment-serialization.html :: shadowrootslotassignment=manual serializes between shadowrootdelegatesfocus and shadowrootclonable
shadow-dom/declarative/declarative-shadow-dom-slot-assignment-serialization.html :: shadowrootslotassignment=named is not serialized as it's the default
shadow-dom/declarative/declarative-shadow-dom-write-to-iframe.html :: `document.write` on inner iframe handles declarative shadow DOM
shadow-dom/declarative/declarative-with-disabled-shadow.html :: Declarative Shadow DOM: declarative shadow should fail if attachShadow() already called
shadow-dom/declarative/innerhtml-before-closing-tag.html :: Declarative Shadow DOM: innerHTML should work while parsing streaming declarative shadow root <template>
shadow-dom/declarative/innerhtml-on-ordinary-template.html :: shadow-dom/declarative/innerhtml-on-ordinary-template.html
shadow-dom/declarative/move-template-before-closing-tag.html :: Moving the template node from invalid parent to valid parent should still not attach
shadow-dom/declarative/script-access.html :: Streaming Declarative Shadow DOM: template .content() should be null
shadow-dom/declarative/tentative/shadowrootadoptedstylesheets/shadowrootadoptedstylesheets-clonenode.html :: Adopted stylesheets resolved from the cloned shadow root style the cloned tree.
shadow-dom/declarative/tentative/shadowrootadoptedstylesheets/shadowrootadoptedstylesheets-clonenode.html :: Cloning after an iframe is removed preserves the attribute without resolving stylesheets.
shadow-dom/declarative/tentative/shadowrootadoptedstylesheets/shadowrootadoptedstylesheets-clonenode.html :: Cloning in an inert document preserves the attribute without resolving stylesheets.
shadow-dom/declarative/tentative/shadowrootadoptedstylesheets/shadowrootadoptedstylesheets-clonenode.html :: document.importNode does NOT inherit the source document's import map resolution.
shadow-dom/declarative/tentative/shadowrootadoptedstylesheets/shadowrootadoptedstylesheets-clonenode.html :: document.importNode resolves shadowrootadoptedstylesheets against the destination document.
shadow-dom/declarative/tentative/shadowrootadoptedstylesheets/shadowrootadoptedstylesheets-invalid-specifier.html :: Mixed valid/invalid specifiers: only valid ones produce entries and apply styles.
shadow-dom/declarative/tentative/shadowrootadoptedstylesheets/shadowrootadoptedstylesheets-invalid-specifier.html :: Unresolvable bare specifier produces no entry and applies no styles.
shadow-dom/event-post-dispatch-listenerless.html :: Non-bubbling composed event is retargeted after listenerless dispatch
shadow-dom/event-post-dispatch-listenerless.html :: relatedTarget is preserved after listenerless dispatch
shadow-dom/event-post-dispatch-listenerless.html :: relatedTarget remains retargetable after listenerless dispatch
shadow-dom/execcommand-insertList-in-shadow.html :: Toggle off List for all the child nodes in the ShadowRoot
shadow-dom/form-control-form-attribute.html :: Shadow form control's form attribute should work also in shadow DOM.
shadow-dom/imperative-slot-api.html :: Assigning invalid nodes should be allowed.
shadow-dom/imperative-slot-initial-fallback.html :: Unassigned imperative slot can render element as the initial fallback
shadow-dom/input-element-list.html :: Input element's list attribute should point to the datalist element in Shadow DOM.
shadow-dom/input-type-radio.html :: input type=radio elements should form a group inside shadow DOM.
shadow-dom/pointer-event-retargeting-leak.https.html :: pointermove.getCoalescedEvents() does not leak closed shadow-dom nodes to host during bubbling
shadow-dom/pointer-event-retargeting-leak.https.html :: pointermove.getCoalescedEvents() does not leak closed shadow-dom nodes to host during capturing
shadow-dom/pointer-event-retargeting-leak.https.html :: pointermove.getPredictedEvents() does not leak closed shadow-dom nodes to host during bubbling
shadow-dom/pointer-event-retargeting-leak.https.html :: pointermove.getPredictedEvents() does not leak closed shadow-dom nodes to host during capturing
shadow-dom/pointer-event-retargeting-leak.https.html :: pointerrawupdate.getCoalescedEvents() does not leak closed shadow-dom nodes to host during bubbling
shadow-dom/pointer-event-retargeting-leak.https.html :: pointerrawupdate.getCoalescedEvents() does not leak closed shadow-dom nodes to host during capturing
shadow-dom/pointer-event-retargeting-leak.https.html :: pointerrawupdate.getPredictedEvents() does not leak closed shadow-dom nodes to host during bubbling
shadow-dom/pointer-event-retargeting-leak.https.html :: pointerrawupdate.getPredictedEvents() does not leak closed shadow-dom nodes to host during capturing
shadow-dom/reference-target/tentative/event-path.html :: Constructed events given a source don't become composed
shadow-dom/reference-target/tentative/form.html :: Changing the reference target of a nested shadow root sets form association
shadow-dom/reference-target/tentative/form.html :: Form association is updated when form is inserted in or removed from shadow DOM, including in nested shadow DOM
shadow-dom/reference-target/tentative/form.html :: Reference target works with form attribute via options.
shadow-dom/reference-target/tentative/form.html :: Reference target works with form attribute.
shadow-dom/reference-target/tentative/form.html :: Reference target works with form-associated custom element.
shadow-dom/reference-target/tentative/form.html :: Reference target works with nested shadow trees.
shadow-dom/reference-target/tentative/form.html :: Reference target works with setAttribute('form')
shadow-dom/reference-target/tentative/label-lifetime.html :: .labels keeps working after its whole tree is removed from the document and only the list is referenced
shadow-dom/slot-assignment-node-moved-by-script-during-insertion.html :: A node moved into a shadow host by a script that runs during insertion keeps its assigned slot
shadow-dom/slot-moved-across-documents-style-recalc.html :: Moving an active slot to another document does not cross-wire style recalc roots
shadow-dom/untriaged/elements-and-dom-objects/extensions-to-element-interface/methods/test-002.html :: A_10_02_02_02_T01
shadow-dom/untriaged/elements-and-dom-objects/shadowroot-object/shadowroot-attributes/test-007.html :: A_10_01_01_03_01_T01
shadow-dom/untriaged/elements-and-dom-objects/shadowroot-object/shadowroot-attributes/test-011.html :: A_10_01_01_05_01_T01
shadow-dom/untriaged/elements-and-dom-objects/shadowroot-object/shadowroot-attributes/test-011.html :: A_10_01_01_05_01_T02
shadow-dom/untriaged/elements-and-dom-objects/shadowroot-object/shadowroot-attributes/test-013.html :: A_10_01_01_07_T01
shadow-dom/untriaged/elements-and-dom-objects/shadowroot-object/shadowroot-methods/test-004.html :: A_10_01_02_04_T01
shadow-dom/untriaged/elements-and-dom-objects/shadowroot-object/shadowroot-methods/test-010.html :: A_10_01_02_09_T01
shadow-dom/untriaged/html-elements-in-shadow-trees/inert-html-elements/test-001.html :: A_08_01_01_T01
shadow-dom/untriaged/html-elements-in-shadow-trees/inert-html-elements/test-002.html :: A_08_01_02_T01
shadow-dom/untriaged/shadow-trees/upper-boundary-encapsulation/test-007.html :: A_04_01_07_T01
shadow-dom/untriaged/shadow-trees/upper-boundary-encapsulation/test-011.html :: A_04_01_11_T2
shadow-dom/untriaged/shadow-trees/upper-boundary-encapsulation/window-named-properties-001.html :: An iframe element in a shadow tree should not be accessible from window's named properties with its "name" attribute value.
shadow-dom/untriaged/styles/test-001.html :: A_06_00_01_T01
shadow-dom/untriaged/styles/test-001.html :: A_06_00_01_T02
shadow-dom/untriaged/styles/test-003.html :: A_06_00_03_T01
shadow-dom/untriaged/styles/test-003.html :: A_06_00_03_T02
shadow-dom/untriaged/styles/test-003.html :: A_06_00_03_T03
shadow-dom/untriaged/styles/test-005.html :: A_06_00_06_T01
shadow-dom/untriaged/styles/test-008.html :: A_06_00_09_T01
shadow-dom/untriaged/user-interaction/active-element/test-001.html :: A_07_03_01_T01
shadow-dom/untriaged/user-interaction/active-element/test-002.html :: A_07_03_02_T01
shadow-dom/untriaged/user-interaction/editing/inheritance-of-content-editable-001.html :: contentEditable of shadow trees must be undefined when contentEditable attribute of shadow host is "inherit"
shadow-dom/untriaged/user-interaction/ranges-and-selections/test-002.html :: A_07_01_02_T01
shadow-dom/untriaged/user-interaction/ranges-and-selections/test-002.html :: A_07_07_02_T02
