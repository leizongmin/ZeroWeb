use super::*;

#[test]
fn service_worker_register_request_round_trips_without_script_source() {
    let message = IpcMessage {
        id: 41,
        kind: IpcMessageKind::ServiceWorkerRequest(ServiceWorkerRequestParams {
            operation: ServiceWorkerOperation::Register {
                script_url: "/sw.js".into(),
                scope: Some("/app/".into()),
                document_url: "https://example.test/page.html".into(),
                update_via_cache: ServiceWorkerUpdateViaCacheWire::None,
                script_type: ServiceWorkerScriptTypeWire::Module,
            },
        }),
    };
    let decoded = roundtrip(message);
    let IpcMessageKind::ServiceWorkerRequest(params) = decoded.kind else {
        panic!("expected ServiceWorkerRequest");
    };
    assert!(params.validate().is_ok());
    assert_eq!(
        params.operation,
        ServiceWorkerOperation::Register {
            script_url: "/sw.js".into(),
            scope: Some("/app/".into()),
            document_url: "https://example.test/page.html".into(),
            update_via_cache: ServiceWorkerUpdateViaCacheWire::None,
            script_type: ServiceWorkerScriptTypeWire::Module,
        }
    );
}

#[test]
fn service_worker_snapshot_response_round_trips() {
    let message = IpcMessage {
        id: 42,
        kind: IpcMessageKind::ServiceWorkerResponse(ServiceWorkerResponseParams {
            result: Ok(ServiceWorkerResult::Snapshot(ServiceWorkerSnapshot {
                registration_id: 7,
                script_url: "https://example.test/sw.js".into(),
                scope: "https://example.test/app/".into(),
                update_via_cache: ServiceWorkerUpdateViaCacheWire::All,
                script_type: ServiceWorkerScriptTypeWire::Module,
                state: ServiceWorkerStateWire::Activated,
            })),
        }),
    };
    let decoded = roundtrip(message);
    let IpcMessageKind::ServiceWorkerResponse(params) = decoded.kind else {
        panic!("expected ServiceWorkerResponse");
    };
    assert_eq!(
        params.result,
        Ok(ServiceWorkerResult::Snapshot(ServiceWorkerSnapshot {
            registration_id: 7,
            script_url: "https://example.test/sw.js".into(),
            scope: "https://example.test/app/".into(),
            update_via_cache: ServiceWorkerUpdateViaCacheWire::All,
            script_type: ServiceWorkerScriptTypeWire::Module,
            state: ServiceWorkerStateWire::Activated,
        }))
    );
}

#[test]
fn service_worker_error_response_round_trips() {
    let message = IpcMessage {
        id: 43,
        kind: IpcMessageKind::ServiceWorkerResponse(ServiceWorkerResponseParams {
            result: Err(ServiceWorkerError {
                code: ServiceWorkerErrorCode::InvalidArgument,
                message: "cross-origin script URL".into(),
            }),
        }),
    };
    let decoded = roundtrip(message);
    let IpcMessageKind::ServiceWorkerResponse(params) = decoded.kind else {
        panic!("expected ServiceWorkerResponse");
    };
    assert_eq!(
        params.result,
        Err(ServiceWorkerError {
            code: ServiceWorkerErrorCode::InvalidArgument,
            message: "cross-origin script URL".into(),
        })
    );
}

#[test]
fn service_worker_request_rejects_oversized_urls() {
    let oversized = "x".repeat(64 * 1024 + 1);
    let params = ServiceWorkerRequestParams {
        operation: ServiceWorkerOperation::Register {
            script_url: oversized,
            scope: None,
            document_url: "https://example.test/".into(),
            update_via_cache: ServiceWorkerUpdateViaCacheWire::Imports,
            script_type: ServiceWorkerScriptTypeWire::Classic,
        },
    };
    assert!(params.validate().is_err());

    let params = ServiceWorkerRequestParams {
        operation: ServiceWorkerOperation::PostMessage {
            registration_id: 1,
            data_json: "x".repeat(1024 * 1024 + 1),
            transferred_port_ids: Vec::new(),
            data_port_index: None,
            target_port_id: None,
        },
    };
    assert!(params.validate().is_err());
}

#[test]
fn service_worker_id_operations_round_trip() {
    for (id, operation) in [
        (1, ServiceWorkerOperation::Snapshot { registration_id: 9 }),
        (2, ServiceWorkerOperation::Unregister { registration_id: 9 }),
        (3, ServiceWorkerOperation::ActivateWaiting { registration_id: 9 }),
    ] {
        let decoded = roundtrip(IpcMessage {
            id,
            kind: IpcMessageKind::ServiceWorkerRequest(ServiceWorkerRequestParams {
                operation: operation.clone(),
            }),
        });
        let IpcMessageKind::ServiceWorkerRequest(params) = decoded.kind else {
            panic!("expected ServiceWorkerRequest");
        };
        assert_eq!(params.operation, operation);
        assert!(params.validate().is_ok());
    }
}

#[test]
fn service_worker_discovery_operations_round_trip() {
    for (id, operation) in [
        (
            4,
            ServiceWorkerOperation::GetRegistration {
                client_url: "https://example.test/app/page".into(),
            },
        ),
        (5, ServiceWorkerOperation::GetRegistrations),
        (6, ServiceWorkerOperation::Controller),
        (
            7,
            ServiceWorkerOperation::PostMessage {
                registration_id: 9,
                data_json: r#"{"value":"hello"}"#.into(),
                transferred_port_ids: Vec::new(),
                data_port_index: None,
                target_port_id: None,
            },
        ),
        (
            8,
            ServiceWorkerOperation::ClientMessages {
                registration_id: 9,
                after_sequence: 2,
            },
        ),
        (9, ServiceWorkerOperation::Update { registration_id: 9 }),
        (
            10,
            ServiceWorkerOperation::ObserveWindowClient {
                client_id: "iframe:#frame".into(),
                client_url: "/frame.html".into(),
                frame_type: "nested".into(),
            },
        ),
        (
            11,
            ServiceWorkerOperation::RemoveWindowClient {
                client_id: "iframe:#frame".into(),
            },
        ),
    ] {
        let decoded = roundtrip(IpcMessage {
            id,
            kind: IpcMessageKind::ServiceWorkerRequest(ServiceWorkerRequestParams {
                operation: operation.clone(),
            }),
        });
        let IpcMessageKind::ServiceWorkerRequest(params) = decoded.kind else {
            panic!("expected ServiceWorkerRequest");
        };
        assert_eq!(params.operation, operation);
        assert!(params.validate().is_ok());
    }
}

#[test]
fn service_worker_state_changes_round_trip() {
    let operation = ServiceWorkerOperation::StateChanges {
        registration_id: 12,
        after_sequence: 1,
    };
    let decoded = roundtrip(IpcMessage {
        id: 45,
        kind: IpcMessageKind::ServiceWorkerRequest(ServiceWorkerRequestParams {
            operation: operation.clone(),
        }),
    });
    let IpcMessageKind::ServiceWorkerRequest(params) = decoded.kind else {
        panic!("expected ServiceWorkerRequest");
    };
    assert_eq!(params.operation, operation);
    assert!(params.validate().is_ok());

    let changes = ServiceWorkerStateChanges {
        latest_sequence: 3,
        states: vec![ServiceWorkerStateWire::Activating, ServiceWorkerStateWire::Activated],
        claim_clients: true,
    };
    let decoded = roundtrip(IpcMessage {
        id: 45,
        kind: IpcMessageKind::ServiceWorkerResponse(ServiceWorkerResponseParams {
            result: Ok(ServiceWorkerResult::StateChanges(changes.clone())),
        }),
    });
    let IpcMessageKind::ServiceWorkerResponse(params) = decoded.kind else {
        panic!("expected ServiceWorkerResponse");
    };
    assert_eq!(params.result, Ok(ServiceWorkerResult::StateChanges(changes)));
}

#[test]
fn service_worker_client_messages_round_trip() {
    let messages = ServiceWorkerClientMessages {
        latest_sequence: 2,
        messages: vec![r#"{"echo":"hello"}"#.into()],
    };
    let decoded = roundtrip(IpcMessage {
        id: 46,
        kind: IpcMessageKind::ServiceWorkerResponse(ServiceWorkerResponseParams {
            result: Ok(ServiceWorkerResult::ClientMessages(messages.clone())),
        }),
    });
    let IpcMessageKind::ServiceWorkerResponse(params) = decoded.kind else {
        panic!("expected ServiceWorkerResponse");
    };
    assert_eq!(params.result, Ok(ServiceWorkerResult::ClientMessages(messages)));
}

#[test]
fn service_worker_update_result_round_trips() {
    let decoded = roundtrip(IpcMessage {
        id: 47,
        kind: IpcMessageKind::ServiceWorkerResponse(ServiceWorkerResponseParams {
            result: Ok(ServiceWorkerResult::Updated {
                registration_id: 13,
                changed: true,
            }),
        }),
    });
    let IpcMessageKind::ServiceWorkerResponse(params) = decoded.kind else {
        panic!("expected ServiceWorkerResponse");
    };
    assert_eq!(
        params.result,
        Ok(ServiceWorkerResult::Updated {
            registration_id: 13,
            changed: true,
        })
    );
}

#[test]
fn service_worker_snapshot_list_response_round_trips() {
    let snapshot = ServiceWorkerSnapshot {
        registration_id: 11,
        script_url: "https://example.test/sw.js".into(),
        scope: "https://example.test/app/".into(),
        update_via_cache: ServiceWorkerUpdateViaCacheWire::Imports,
        script_type: ServiceWorkerScriptTypeWire::Classic,
        state: ServiceWorkerStateWire::Activated,
    };
    for result in [
        ServiceWorkerResult::OptionalSnapshot(Some(snapshot.clone())),
        ServiceWorkerResult::OptionalSnapshot(None),
        ServiceWorkerResult::Snapshots(vec![snapshot.clone()]),
    ] {
        let decoded = roundtrip(IpcMessage {
            id: 44,
            kind: IpcMessageKind::ServiceWorkerResponse(ServiceWorkerResponseParams {
                result: Ok(result.clone()),
            }),
        });
        let IpcMessageKind::ServiceWorkerResponse(params) = decoded.kind else {
            panic!("expected ServiceWorkerResponse");
        };
        assert_eq!(params.result, Ok(result));
    }
}

#[test]
fn service_worker_discovery_rejects_invalid_client_url() {
    assert!(
        ServiceWorkerRequestParams {
            operation: ServiceWorkerOperation::GetRegistration {
                client_url: String::new(),
            },
        }
        .validate()
        .is_err()
    );
    assert!(
        ServiceWorkerRequestParams {
            operation: ServiceWorkerOperation::GetRegistration {
                client_url: "x".repeat(64 * 1024 + 1),
            },
        }
        .validate()
        .is_err()
    );
    assert!(
        ServiceWorkerRequestParams {
            operation: ServiceWorkerOperation::ObserveWindowClient {
                client_id: String::new(),
                client_url: "https://example.test/frame.html".into(),
                frame_type: "nested".into(),
            },
        }
        .validate()
        .is_err()
    );
    assert!(
        ServiceWorkerRequestParams {
            operation: ServiceWorkerOperation::ObserveWindowClient {
                client_id: "iframe:#frame".into(),
                client_url: "https://example.test/frame.html".into(),
                frame_type: "none".into(),
            },
        }
        .validate()
        .is_err()
    );
    assert!(
        ServiceWorkerRequestParams {
            operation: ServiceWorkerOperation::RemoveWindowClient {
                client_id: String::new(),
            },
        }
        .validate()
        .is_err()
    );
}

#[test]
fn service_worker_nested_enum_discriminants_remain_append_only() {
    fn discriminant(value: &impl serde::Serialize) -> u32 {
        let bytes = bincode::serialize(value).unwrap();
        u32::from_le_bytes(bytes[..4].try_into().unwrap())
    }

    assert_eq!(
        discriminant(&ServiceWorkerOperation::Register {
            script_url: "/sw.js".into(),
            scope: None,
            document_url: "https://example.test/".into(),
            update_via_cache: ServiceWorkerUpdateViaCacheWire::Imports,
            script_type: ServiceWorkerScriptTypeWire::Classic,
        }),
        0
    );
    assert_eq!(
        discriminant(&ServiceWorkerOperation::Snapshot { registration_id: 1 }),
        1
    );
    assert_eq!(
        discriminant(&ServiceWorkerOperation::Unregister { registration_id: 1 }),
        2
    );
    assert_eq!(
        discriminant(&ServiceWorkerOperation::ActivateWaiting { registration_id: 1 }),
        3
    );
    assert_eq!(
        discriminant(&ServiceWorkerOperation::GetRegistration {
            client_url: "https://example.test/".into(),
        }),
        4
    );
    assert_eq!(discriminant(&ServiceWorkerOperation::GetRegistrations), 5);
    assert_eq!(
        discriminant(&ServiceWorkerOperation::StateChanges {
            registration_id: 1,
            after_sequence: 0,
        }),
        6
    );
    assert_eq!(discriminant(&ServiceWorkerOperation::Controller), 7);
    assert_eq!(
        discriminant(&ServiceWorkerOperation::PostMessage {
            registration_id: 1,
            data_json: "null".into(),
            transferred_port_ids: Vec::new(),
            data_port_index: None,
            target_port_id: None,
        }),
        8
    );
    assert_eq!(
        discriminant(&ServiceWorkerOperation::ClientMessages {
            registration_id: 1,
            after_sequence: 0,
        }),
        9
    );
    assert_eq!(discriminant(&ServiceWorkerOperation::Update { registration_id: 1 }), 10);
    assert_eq!(
        discriminant(&ServiceWorkerOperation::ObserveWindowClient {
            client_id: "iframe:#frame".into(),
            client_url: "https://example.test/frame.html".into(),
            frame_type: "nested".into(),
        }),
        11
    );
    assert_eq!(
        discriminant(&ServiceWorkerOperation::RemoveWindowClient {
            client_id: "iframe:#frame".into(),
        }),
        12
    );

    assert_eq!(discriminant(&ServiceWorkerResult::Registered { registration_id: 1 }), 0);
    assert_eq!(
        discriminant(&ServiceWorkerResult::Snapshot(ServiceWorkerSnapshot {
            registration_id: 1,
            script_url: "https://example.test/sw.js".into(),
            scope: "https://example.test/".into(),
            update_via_cache: ServiceWorkerUpdateViaCacheWire::Imports,
            script_type: ServiceWorkerScriptTypeWire::Classic,
            state: ServiceWorkerStateWire::Activated,
        })),
        1
    );
    assert_eq!(discriminant(&ServiceWorkerResult::Boolean(true)), 2);
    assert_eq!(discriminant(&ServiceWorkerResult::Empty), 3);
    assert_eq!(discriminant(&ServiceWorkerResult::OptionalSnapshot(None)), 4);
    assert_eq!(discriminant(&ServiceWorkerResult::Snapshots(Vec::new())), 5);
    assert_eq!(
        discriminant(&ServiceWorkerResult::StateChanges(ServiceWorkerStateChanges {
            latest_sequence: 0,
            states: Vec::new(),
            claim_clients: false,
        })),
        6
    );
    assert_eq!(
        discriminant(&ServiceWorkerResult::ClientMessages(ServiceWorkerClientMessages {
            latest_sequence: 0,
            messages: Vec::new(),
        })),
        7
    );
    assert_eq!(
        discriminant(&ServiceWorkerResult::Updated {
            registration_id: 1,
            changed: true,
        }),
        8
    );

    for (index, code) in [
        ServiceWorkerErrorCode::InvalidArgument,
        ServiceWorkerErrorCode::NotFound,
        ServiceWorkerErrorCode::InvalidState,
        ServiceWorkerErrorCode::Network,
        ServiceWorkerErrorCode::Script,
        ServiceWorkerErrorCode::Capacity,
        ServiceWorkerErrorCode::Internal,
        ServiceWorkerErrorCode::Security,
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(discriminant(&code), index as u32);
    }
}

#[test]
fn service_worker_host_command_round_trips_and_validates() {
    let message = IpcMessage {
        id: 51,
        kind: IpcMessageKind::ServiceWorkerHostCommand(ServiceWorkerHostCommandParams {
            registration_id: 7,
            command: ServiceWorkerHostCommand::Evaluate {
                script_url: "https://example.test/sw.js".into(),
                scope_url: "https://example.test/".into(),
                initial_peers: Default::default(),
                script: "globalThis.ready = true;".into(),
                script_type: ServiceWorkerScriptTypeWire::Module,
            },
        }),
    };
    let decoded = roundtrip(message);
    let IpcMessageKind::ServiceWorkerHostCommand(params) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert!(params.validate().is_ok());
    assert_eq!(
        params.command,
        ServiceWorkerHostCommand::Evaluate {
            script_url: "https://example.test/sw.js".into(),
            scope_url: "https://example.test/".into(),
            initial_peers: Default::default(),
            script: "globalThis.ready = true;".into(),
            script_type: ServiceWorkerScriptTypeWire::Module,
        }
    );

    let invalid = ServiceWorkerHostCommandParams {
        registration_id: 7,
        command: ServiceWorkerHostCommand::Evaluate {
            script_url: String::new(),
            scope_url: "https://example.test/".into(),
            initial_peers: Default::default(),
            script: "void 0;".into(),
            script_type: ServiceWorkerScriptTypeWire::Classic,
        },
    };
    assert!(invalid.validate().is_err());
}

#[test]
fn service_worker_host_fetch_command_and_event_round_trip() {
    let command = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::DispatchFetch {
            event_id: 21,
            clients_claim_allowed: true,
            request: ServiceWorkerFetchRequestWire {
                url: "https://example.test/app/data".into(),
                method: "POST".into(),
                headers: vec![("x-test".into(), "yes".into())],
                body: Some("payload".into()),
                credentials: None,
                client_id: Some("client-1".into()),
                resulting_client_id: None,
                referrer: Some("https://example.test/app/page".into()),
                is_reload_navigation: false,
                is_history_navigation: false,
            },
        },
    };
    assert!(command.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 53,
        kind: IpcMessageKind::ServiceWorkerHostCommand(command.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostCommand(decoded_command) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert_eq!(decoded_command, command);

    let push_command = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::DispatchPush {
            data: Some(b"push-ok".to_vec()),
        },
    };
    assert!(push_command.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 54,
        kind: IpcMessageKind::ServiceWorkerHostCommand(push_command.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostCommand(decoded_command) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert_eq!(decoded_command, push_command);

    let empty_push = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::DispatchPush { data: None },
    };
    assert!(empty_push.validate().is_ok());

    let oversized_push = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::DispatchPush {
            data: Some(vec![0; 16 * 1024 * 1024 + 1]),
        },
    };
    assert!(oversized_push.validate().is_err());

    let background_fetch_command = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::DispatchBackgroundFetch {
            event_type: "backgroundfetchsuccess".into(),
            payload_json: r#"{"registration":{"id":"job-1"},"records":[]}"#.into(),
        },
    };
    assert!(background_fetch_command.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 55,
        kind: IpcMessageKind::ServiceWorkerHostCommand(background_fetch_command.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostCommand(decoded_command) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert_eq!(decoded_command, background_fetch_command);

    let missing_event_type = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::DispatchBackgroundFetch {
            event_type: String::new(),
            payload_json: "{}".into(),
        },
    };
    assert!(missing_event_type.validate().is_err());

    let event = ServiceWorkerHostEventParams {
        registration_id: 8,
        event: ServiceWorkerHostEvent::FetchSettled {
            event_id: 21,
            request_url: "https://example.test/app/data".into(),
            response: Some(ServiceWorkerFetchResponseWire {
                status: 202,
                status_text: "Accepted".into(),
                response_type: "default".into(),
                headers: vec![("x-sw".into(), "hit".into())],
                body: "intercepted".into(),
            }),
            failed: false,
            message: String::new(),
        },
    };
    assert!(event.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 54,
        kind: IpcMessageKind::ServiceWorkerHostEvent(event.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostEvent(decoded_event) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(decoded_event, event);

    let cache_event = ServiceWorkerHostEventParams {
        registration_id: 8,
        event: ServiceWorkerHostEvent::CacheStorageRequested {
            request_id: 5,
            request: ServiceWorkerCacheStorageRequestWire::Match {
                cache_name: None,
                cache_id: None,
                request: ServiceWorkerFetchRequestWire {
                    url: "https://example.test/app/cached".into(),
                    method: "GET".into(),
                    headers: vec![("accept".into(), "text/plain".into())],
                    body: None,
                    credentials: None,
                    client_id: None,
                    resulting_client_id: None,
                    referrer: None,
                    is_reload_navigation: false,
                    is_history_navigation: false,
                },
                options: ServiceWorkerCacheQueryOptionsWire {
                    ignore_search: true,
                    ignore_method: true,
                    ignore_vary: true,
                },
            },
        },
    };
    assert!(cache_event.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 55,
        kind: IpcMessageKind::ServiceWorkerHostEvent(cache_event.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostEvent(decoded_event) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(decoded_event, cache_event);

    let cache_command = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::CompleteCacheStorage {
            request_id: 5,
            result: Ok(ServiceWorkerCacheStorageResultWire::Match(Some(
                ServiceWorkerFetchResponseWire {
                    status: 200,
                    status_text: "OK".into(),
                    response_type: "default".into(),
                    headers: vec![("x-cache".into(), "hit".into())],
                    body: "cached".into(),
                },
            ))),
        },
    };
    assert!(cache_command.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 56,
        kind: IpcMessageKind::ServiceWorkerHostCommand(cache_command.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostCommand(decoded_command) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert_eq!(decoded_command, cache_command);

    let cache_put_event = ServiceWorkerHostEventParams {
        registration_id: 8,
        event: ServiceWorkerHostEvent::CacheStorageRequested {
            request_id: 6,
            request: ServiceWorkerCacheStorageRequestWire::Put {
                cache_name: "runtime".into(),
                cache_id: None,
                request: ServiceWorkerFetchRequestWire {
                    url: "https://example.test/app/cached".into(),
                    method: "GET".into(),
                    headers: Vec::new(),
                    body: None,
                    credentials: None,
                    client_id: None,
                    resulting_client_id: None,
                    referrer: None,
                    is_reload_navigation: false,
                    is_history_navigation: false,
                },
                response: ServiceWorkerFetchResponseWire {
                    status: 200,
                    status_text: "OK".into(),
                    response_type: "default".into(),
                    headers: vec![("x-cache".into(), "put".into())],
                    body: "cached".into(),
                },
            },
        },
    };
    assert!(cache_put_event.validate().is_ok());

    let cache_done_command = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::CompleteCacheStorage {
            request_id: 6,
            result: Ok(ServiceWorkerCacheStorageResultWire::Done),
        },
    };
    assert!(cache_done_command.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 57,
        kind: IpcMessageKind::ServiceWorkerHostCommand(cache_done_command.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostCommand(decoded_command) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert_eq!(decoded_command, cache_done_command);

    let cache_open_command = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::CompleteCacheStorage {
            request_id: 7,
            result: Ok(ServiceWorkerCacheStorageResultWire::Open {
                cache_name: "runtime".into(),
                cache_name_units: "00720075006e00740069006d0065".into(),
                cache_id: 1,
            }),
        },
    };
    assert!(cache_open_command.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 58,
        kind: IpcMessageKind::ServiceWorkerHostCommand(cache_open_command.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostCommand(decoded_command) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert_eq!(decoded_command, cache_open_command);

    let cache_open_event = ServiceWorkerHostEventParams {
        registration_id: 8,
        event: ServiceWorkerHostEvent::CacheStorageRequested {
            request_id: 7,
            request: ServiceWorkerCacheStorageRequestWire::Open {
                cache_name: "runtime".into(),
            },
        },
    };
    assert!(cache_open_event.validate().is_ok());

    let cache_match_all_event = ServiceWorkerHostEventParams {
        registration_id: 8,
        event: ServiceWorkerHostEvent::CacheStorageRequested {
            request_id: 8,
            request: ServiceWorkerCacheStorageRequestWire::MatchAll {
                cache_name: "runtime".into(),
                cache_id: None,
                request: Some(ServiceWorkerFetchRequestWire {
                    url: "https://example.test/app/cached".into(),
                    method: "GET".into(),
                    headers: Vec::new(),
                    body: None,
                    credentials: None,
                    client_id: None,
                    resulting_client_id: None,
                    referrer: None,
                    is_reload_navigation: false,
                    is_history_navigation: false,
                }),
                options: ServiceWorkerCacheQueryOptionsWire::default(),
            },
        },
    };
    assert!(cache_match_all_event.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 59,
        kind: IpcMessageKind::ServiceWorkerHostEvent(cache_match_all_event.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostEvent(decoded_event) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(decoded_event, cache_match_all_event);

    let cache_keys_event = ServiceWorkerHostEventParams {
        registration_id: 8,
        event: ServiceWorkerHostEvent::CacheStorageRequested {
            request_id: 9,
            request: ServiceWorkerCacheStorageRequestWire::Keys {
                cache_name: "runtime".into(),
                cache_id: None,
                request: None,
                options: ServiceWorkerCacheQueryOptionsWire::default(),
            },
        },
    };
    assert!(cache_keys_event.validate().is_ok());

    let cache_delete_event = ServiceWorkerHostEventParams {
        registration_id: 8,
        event: ServiceWorkerHostEvent::CacheStorageRequested {
            request_id: 10,
            request: ServiceWorkerCacheStorageRequestWire::Delete {
                cache_name: "runtime".into(),
                cache_id: None,
                request: ServiceWorkerFetchRequestWire {
                    url: "https://example.test/app/cached?version=2".into(),
                    method: "GET".into(),
                    headers: Vec::new(),
                    body: None,
                    credentials: None,
                    client_id: None,
                    resulting_client_id: None,
                    referrer: None,
                    is_reload_navigation: false,
                    is_history_navigation: false,
                },
                options: ServiceWorkerCacheQueryOptionsWire {
                    ignore_search: true,
                    ignore_method: false,
                    ignore_vary: false,
                },
            },
        },
    };
    assert!(cache_delete_event.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 61,
        kind: IpcMessageKind::ServiceWorkerHostEvent(cache_delete_event.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostEvent(decoded_event) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(decoded_event, cache_delete_event);

    let cache_storage_has_event = ServiceWorkerHostEventParams {
        registration_id: 8,
        event: ServiceWorkerHostEvent::CacheStorageRequested {
            request_id: 11,
            request: ServiceWorkerCacheStorageRequestWire::StorageHas {
                cache_name: "runtime".into(),
            },
        },
    };
    assert!(cache_storage_has_event.validate().is_ok());

    let cache_storage_delete_event = ServiceWorkerHostEventParams {
        registration_id: 8,
        event: ServiceWorkerHostEvent::CacheStorageRequested {
            request_id: 12,
            request: ServiceWorkerCacheStorageRequestWire::StorageDelete {
                cache_name: "runtime".into(),
            },
        },
    };
    assert!(cache_storage_delete_event.validate().is_ok());

    let cache_storage_keys_event = ServiceWorkerHostEventParams {
        registration_id: 8,
        event: ServiceWorkerHostEvent::CacheStorageRequested {
            request_id: 13,
            request: ServiceWorkerCacheStorageRequestWire::StorageKeys,
        },
    };
    assert!(cache_storage_keys_event.validate().is_ok());

    let cache_lists_command = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::CompleteCacheStorage {
            request_id: 8,
            result: Ok(ServiceWorkerCacheStorageResultWire::MatchAll(vec![
                ServiceWorkerFetchResponseWire {
                    status: 200,
                    status_text: "OK".into(),
                    response_type: "default".into(),
                    headers: vec![("x-cache".into(), "hit".into())],
                    body: "cached".into(),
                },
            ])),
        },
    };
    assert!(cache_lists_command.validate().is_ok());

    let cache_keys_command = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::CompleteCacheStorage {
            request_id: 9,
            result: Ok(ServiceWorkerCacheStorageResultWire::Keys(vec![
                ServiceWorkerFetchRequestWire {
                    url: "https://example.test/app/cached".into(),
                    method: "GET".into(),
                    headers: Vec::new(),
                    body: None,
                    credentials: None,
                    client_id: None,
                    resulting_client_id: None,
                    referrer: None,
                    is_reload_navigation: false,
                    is_history_navigation: false,
                },
            ])),
        },
    };
    assert!(cache_keys_command.validate().is_ok());

    let cache_bool_command = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::CompleteCacheStorage {
            request_id: 10,
            result: Ok(ServiceWorkerCacheStorageResultWire::Bool(true)),
        },
    };
    assert!(cache_bool_command.validate().is_ok());

    let cache_storage_keys_command = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::CompleteCacheStorage {
            request_id: 13,
            result: Ok(ServiceWorkerCacheStorageResultWire::StorageKeys(vec![
                "runtime".into(),
                "assets".into(),
            ])),
        },
    };
    assert!(cache_storage_keys_command.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 61,
        kind: IpcMessageKind::ServiceWorkerHostCommand(cache_storage_keys_command.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostCommand(decoded_command) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert_eq!(decoded_command, cache_storage_keys_command);

    let worker_fetch_event = ServiceWorkerHostEventParams {
        registration_id: 8,
        event: ServiceWorkerHostEvent::FetchRequested {
            request_id: 14,
            request: ServiceWorkerFetchRequestWire {
                url: "https://example.test/app/network.txt".into(),
                method: "GET".into(),
                headers: vec![("accept".into(), "text/plain".into())],
                body: None,
                credentials: None,
                client_id: Some("client-1".into()),
                resulting_client_id: None,
                referrer: None,
                is_reload_navigation: false,
                is_history_navigation: false,
            },
        },
    };
    assert!(worker_fetch_event.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 60,
        kind: IpcMessageKind::ServiceWorkerHostEvent(worker_fetch_event.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostEvent(decoded_event) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(decoded_event, worker_fetch_event);

    let worker_fetch_command = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::CompleteFetch {
            request_id: 10,
            result: Ok(ServiceWorkerFetchResponseWire {
                status: 200,
                status_text: "OK".into(),
                response_type: "default".into(),
                headers: vec![("content-type".into(), "text/plain".into())],
                body: "network".into(),
            }),
        },
    };
    assert!(worker_fetch_command.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 61,
        kind: IpcMessageKind::ServiceWorkerHostCommand(worker_fetch_command.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostCommand(decoded_command) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert_eq!(decoded_command, worker_fetch_command);

    assert!(
        ServiceWorkerHostCommandParams {
            registration_id: 8,
            command: ServiceWorkerHostCommand::CompleteCacheStorage {
                request_id: 0,
                result: Ok(ServiceWorkerCacheStorageResultWire::Done),
            },
        }
        .validate()
        .is_err()
    );

    assert!(
        ServiceWorkerHostEventParams {
            registration_id: 8,
            event: ServiceWorkerHostEvent::CacheStorageRequested {
                request_id: 6,
                request: ServiceWorkerCacheStorageRequestWire::Put {
                    cache_name: "runtime".into(),
                    cache_id: None,
                    request: ServiceWorkerFetchRequestWire {
                        url: "https://example.test/app/cached".into(),
                        method: "GET".into(),
                        headers: Vec::new(),
                        body: None,
                        credentials: None,
                        client_id: None,
                        resulting_client_id: None,
                        referrer: None,
                        is_reload_navigation: false,
                        is_history_navigation: false,
                    },
                    response: ServiceWorkerFetchResponseWire {
                        status: 600,
                        status_text: String::new(),
                        response_type: "default".into(),
                        headers: Vec::new(),
                        body: String::new(),
                    },
                },
            },
        }
        .validate()
        .is_err()
    );

    assert!(
        ServiceWorkerHostEventParams {
            registration_id: 8,
            event: ServiceWorkerHostEvent::CacheStorageRequested {
                request_id: 6,
                request: ServiceWorkerCacheStorageRequestWire::Open {
                    cache_name: "x".repeat(1025),
                },
            },
        }
        .validate()
        .is_err()
    );

    let legacy_fetch_error = ServiceWorkerHostCommandParams {
        registration_id: 8,
        command: ServiceWorkerHostCommand::CompleteCacheStorage {
            request_id: 5,
            result: Ok(ServiceWorkerCacheStorageResultWire::Match(Some(
                ServiceWorkerFetchResponseWire {
                    status: 600,
                    status_text: String::new(),
                    response_type: "default".into(),
                    headers: Vec::new(),
                    body: String::new(),
                },
            ))),
        },
    };
    assert!(legacy_fetch_error.validate().is_err());

    let legacy_event_error = ServiceWorkerHostEventParams {
        registration_id: 8,
        event: ServiceWorkerHostEvent::CacheStorageRequested {
            request_id: 0,
            request: ServiceWorkerCacheStorageRequestWire::Match {
                cache_name: None,
                cache_id: None,
                request: ServiceWorkerFetchRequestWire {
                    url: "https://example.test/app/cached".into(),
                    method: "GET".into(),
                    headers: Vec::new(),
                    body: None,
                    credentials: None,
                    client_id: None,
                    resulting_client_id: None,
                    referrer: None,
                    is_reload_navigation: false,
                    is_history_navigation: false,
                },
                options: ServiceWorkerCacheQueryOptionsWire::default(),
            },
        },
    };
    assert!(legacy_event_error.validate().is_err());

    assert!(
        ServiceWorkerHostEventParams {
            registration_id: 8,
            event: ServiceWorkerHostEvent::FetchRequested {
                request_id: 0,
                request: ServiceWorkerFetchRequestWire {
                    url: "https://example.test/app/network.txt".into(),
                    method: "GET".into(),
                    headers: Vec::new(),
                    body: None,
                    credentials: None,
                    client_id: None,
                    resulting_client_id: None,
                    referrer: None,
                    is_reload_navigation: false,
                    is_history_navigation: false,
                },
            },
        }
        .validate()
        .is_err()
    );

    assert!(
        ServiceWorkerHostCommandParams {
            registration_id: 8,
            command: ServiceWorkerHostCommand::CompleteFetch {
                request_id: 10,
                result: Ok(ServiceWorkerFetchResponseWire {
                    status: 600,
                    status_text: String::new(),
                    response_type: "default".into(),
                    headers: Vec::new(),
                    body: String::new(),
                }),
            },
        }
        .validate()
        .is_err()
    );

    assert!(
        ServiceWorkerHostCommandParams {
            registration_id: 8,
            command: ServiceWorkerHostCommand::DispatchFetch {
                event_id: 22,
                clients_claim_allowed: true,
                request: ServiceWorkerFetchRequestWire {
                    url: String::new(),
                    method: "GET".into(),
                    headers: Vec::new(),
                    body: None,
                    credentials: None,
                    client_id: None,
                    resulting_client_id: None,
                    referrer: None,
                    is_reload_navigation: false,
                    is_history_navigation: false,
                },
            },
        }
        .validate()
        .is_err()
    );
    assert!(
        ServiceWorkerHostEventParams {
            registration_id: 8,
            event: ServiceWorkerHostEvent::FetchSettled {
                event_id: 21,
                request_url: "https://example.test/app/data".into(),
                response: Some(ServiceWorkerFetchResponseWire {
                    status: 199,
                    status_text: String::new(),
                    response_type: "default".into(),
                    headers: Vec::new(),
                    body: String::new(),
                }),
                failed: false,
                message: String::new(),
            },
        }
        .validate()
        .is_err()
    );
    assert!(
        ServiceWorkerHostEventParams {
            registration_id: 8,
            event: ServiceWorkerHostEvent::CacheStorageRequested {
                request_id: 0,
                request: ServiceWorkerCacheStorageRequestWire::Match {
                    cache_name: None,
                    cache_id: None,
                    request: ServiceWorkerFetchRequestWire {
                        url: "https://example.test/app/cached".into(),
                        method: "GET".into(),
                        headers: Vec::new(),
                        body: None,
                        credentials: None,
                        client_id: None,
                        resulting_client_id: None,
                        referrer: None,
                        is_reload_navigation: false,
                        is_history_navigation: false,
                    },
                    options: ServiceWorkerCacheQueryOptionsWire::default(),
                },
            },
        }
        .validate()
        .is_err()
    );
    assert!(
        ServiceWorkerHostEventParams {
            registration_id: 8,
            event: ServiceWorkerHostEvent::CacheStorageRequested {
                request_id: 6,
                request: ServiceWorkerCacheStorageRequestWire::Put {
                    cache_name: "runtime".into(),
                    cache_id: None,
                    request: ServiceWorkerFetchRequestWire {
                        url: "https://example.test/app/cached".into(),
                        method: "GET".into(),
                        headers: Vec::new(),
                        body: None,
                        credentials: None,
                        client_id: None,
                        resulting_client_id: None,
                        referrer: None,
                        is_reload_navigation: false,
                        is_history_navigation: false,
                    },
                    response: ServiceWorkerFetchResponseWire {
                        status: 0,
                        status_text: String::new(),
                        response_type: "default".into(),
                        headers: Vec::new(),
                        body: String::new(),
                    },
                },
            },
        }
        .validate()
        .is_ok()
    );
    assert!(
        ServiceWorkerHostEventParams {
            registration_id: 8,
            event: ServiceWorkerHostEvent::CacheStorageRequested {
                request_id: 6,
                request: ServiceWorkerCacheStorageRequestWire::Put {
                    cache_name: "runtime".into(),
                    cache_id: None,
                    request: ServiceWorkerFetchRequestWire {
                        url: "https://example.test/app/cached".into(),
                        method: "GET".into(),
                        headers: Vec::new(),
                        body: None,
                        credentials: None,
                        client_id: None,
                        resulting_client_id: None,
                        referrer: None,
                        is_reload_navigation: false,
                        is_history_navigation: false,
                    },
                    response: ServiceWorkerFetchResponseWire {
                        status: 0,
                        status_text: String::new(),
                        response_type: "error".into(),
                        headers: Vec::new(),
                        body: String::new(),
                    },
                },
            },
        }
        .validate()
        .is_ok()
    );
    assert!(
        ServiceWorkerHostCommandParams {
            registration_id: 8,
            command: ServiceWorkerHostCommand::CompleteCacheStorage {
                request_id: 5,
                result: Ok(ServiceWorkerCacheStorageResultWire::Match(Some(
                    ServiceWorkerFetchResponseWire {
                        status: 600,
                        status_text: String::new(),
                        response_type: "default".into(),
                        headers: Vec::new(),
                        body: String::new(),
                    },
                ))),
            },
        }
        .validate()
        .is_err()
    );
    assert!(
        ServiceWorkerHostCommandParams {
            registration_id: 8,
            command: ServiceWorkerHostCommand::CompleteCacheStorage {
                request_id: 5,
                result: Ok(ServiceWorkerCacheStorageResultWire::MatchAll(vec![
                    ServiceWorkerFetchResponseWire {
                        status: 600,
                        status_text: String::new(),
                        response_type: "default".into(),
                        headers: Vec::new(),
                        body: String::new(),
                    },
                ])),
            },
        }
        .validate()
        .is_err()
    );
    assert!(
        ServiceWorkerHostCommandParams {
            registration_id: 8,
            command: ServiceWorkerHostCommand::CompleteCacheStorage {
                request_id: 5,
                result: Ok(ServiceWorkerCacheStorageResultWire::Keys(vec![
                    ServiceWorkerFetchRequestWire {
                        url: String::new(),
                        method: "GET".into(),
                        headers: Vec::new(),
                        body: None,
                        credentials: None,
                        client_id: None,
                        resulting_client_id: None,
                        referrer: None,
                        is_reload_navigation: false,
                        is_history_navigation: false,
                    },
                ])),
            },
        }
        .validate()
        .is_err()
    );
}

#[test]
fn service_worker_fetch_response_rejects_invalid_header_fields() {
    assert!(
        ServiceWorkerHostCommandParams {
            registration_id: 8,
            command: ServiceWorkerHostCommand::CompleteFetch {
                request_id: 10,
                result: Ok(ServiceWorkerFetchResponseWire {
                    status: 200,
                    status_text: "OK".into(),
                    response_type: "default".into(),
                    headers: vec![("bad name".into(), "value".into())],
                    body: String::new(),
                }),
            },
        }
        .validate()
        .is_err()
    );

    assert!(
        ServiceWorkerHostEventParams {
            registration_id: 8,
            event: ServiceWorkerHostEvent::FetchSettled {
                event_id: 21,
                request_url: "https://example.test/app/data".into(),
                response: Some(ServiceWorkerFetchResponseWire {
                    status: 200,
                    status_text: "OK".into(),
                    response_type: "default".into(),
                    headers: vec![("x-test".into(), "bad\0value".into())],
                    body: String::new(),
                }),
                failed: false,
                message: String::new(),
            },
        }
        .validate()
        .is_err()
    );

    assert!(
        ServiceWorkerHostCommandParams {
            registration_id: 8,
            command: ServiceWorkerHostCommand::CompleteCacheStorage {
                request_id: 5,
                result: Ok(ServiceWorkerCacheStorageResultWire::Match(Some(
                    ServiceWorkerFetchResponseWire {
                        status: 200,
                        status_text: "OK".into(),
                        response_type: "default".into(),
                        headers: vec![("x-test".into(), "bad\r\nvalue".into())],
                        body: String::new(),
                    },
                ))),
            },
        }
        .validate()
        .is_err()
    );
}

#[test]
fn service_worker_host_event_round_trips() {
    let message = IpcMessage {
        id: 52,
        kind: IpcMessageKind::ServiceWorkerHostEvent(ServiceWorkerHostEventParams {
            registration_id: 7,
            event: ServiceWorkerHostEvent::ScriptError {
                script_url: "https://example.test/sw.js".into(),
                kind: ServiceWorkerScriptErrorKindWire::Compile,
                message: "SyntaxError".into(),
            },
        }),
    };
    let decoded = roundtrip(message);
    let IpcMessageKind::ServiceWorkerHostEvent(params) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(
        params.event,
        ServiceWorkerHostEvent::ScriptError {
            script_url: "https://example.test/sw.js".into(),
            kind: ServiceWorkerScriptErrorKindWire::Compile,
            message: "SyntaxError".into(),
        }
    );
}

#[test]
fn service_worker_host_message_command_round_trips_and_validates() {
    let message = IpcMessage {
        id: 53,
        kind: IpcMessageKind::ServiceWorkerHostCommand(ServiceWorkerHostCommandParams {
            registration_id: 4,
            command: ServiceWorkerHostCommand::DispatchMessage {
                event_id: 11,
                data_json: "{\"type\":\"ping\"}".into(),
                client_id: "tab-7".into(),
                client_url: "https://example.test/page".into(),
                client_frame_type: "top-level".into(),
                client_focused: true,
                transferred_port_ids: Vec::new(),
                data_port_index: None,
                target_port_id: None,
                clients_claim_allowed: true,
            },
        }),
    };
    let decoded = roundtrip(message);
    let IpcMessageKind::ServiceWorkerHostCommand(params) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert!(params.validate().is_ok());
    assert!(matches!(
        params.command,
        ServiceWorkerHostCommand::DispatchMessage { event_id: 11, ref client_id, .. } if client_id == "tab-7"
    ));

    let invalid = ServiceWorkerHostCommandParams {
        registration_id: 4,
        command: ServiceWorkerHostCommand::DispatchMessage {
            event_id: 11,
            data_json: "null".into(),
            client_id: String::new(),
            client_url: "https://example.test/page".into(),
            client_frame_type: "top-level".into(),
            client_focused: true,
            transferred_port_ids: Vec::new(),
            data_port_index: None,
            target_port_id: None,
            clients_claim_allowed: true,
        },
    };
    assert!(invalid.validate().is_err());
}

#[test]
fn service_worker_host_message_event_round_trips() {
    let message = IpcMessage {
        id: 54,
        kind: IpcMessageKind::ServiceWorkerHostEvent(ServiceWorkerHostEventParams {
            registration_id: 4,
            event: ServiceWorkerHostEvent::MessageDispatched {
                event_id: 11,
                client_id: "tab-7".into(),
                outbound: vec!["{\"type\":\"pong\"}".into()],
            },
        }),
    };
    let decoded = roundtrip(message);
    let IpcMessageKind::ServiceWorkerHostEvent(params) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(
        params.event,
        ServiceWorkerHostEvent::MessageDispatched {
            event_id: 11,
            client_id: "tab-7".into(),
            outbound: vec!["{\"type\":\"pong\"}".into()],
        }
    );

    let settled = IpcMessage {
        id: 55,
        kind: IpcMessageKind::ServiceWorkerHostEvent(ServiceWorkerHostEventParams {
            registration_id: 4,
            event: ServiceWorkerHostEvent::LifecycleSettled {
                phase: ServiceWorkerLifecycleWire::Install,
                succeeded: true,
                skip_waiting: true,
                claim_clients: false,
                message: String::new(),
            },
        }),
    };
    let decoded = roundtrip(settled);
    let IpcMessageKind::ServiceWorkerHostEvent(params) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(
        params.event,
        ServiceWorkerHostEvent::LifecycleSettled {
            phase: ServiceWorkerLifecycleWire::Install,
            succeeded: true,
            skip_waiting: true,
            claim_clients: false,
            message: String::new(),
        }
    );
}

#[test]
fn service_worker_message_port_and_update_wires_round_trip() {
    let request = ServiceWorkerRequestParams {
        operation: ServiceWorkerOperation::PostMessage {
            registration_id: 7,
            data_json: "null".into(),
            transferred_port_ids: vec![2],
            data_port_index: Some(0),
            target_port_id: None,
        },
    };
    assert!(request.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 70,
        kind: IpcMessageKind::ServiceWorkerRequest(request.clone()),
    });
    let IpcMessageKind::ServiceWorkerRequest(decoded_request) = decoded.kind else {
        panic!("expected ServiceWorkerRequest");
    };
    assert_eq!(decoded_request, request);

    let event = ServiceWorkerHostEventParams {
        registration_id: 7,
        event: ServiceWorkerHostEvent::UpdateRequested { request_id: 11 },
    };
    assert!(event.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 71,
        kind: IpcMessageKind::ServiceWorkerHostEvent(event.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostEvent(decoded_event) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(decoded_event, event);

    let command = ServiceWorkerHostCommandParams {
        registration_id: 7,
        command: ServiceWorkerHostCommand::CompleteUpdate {
            request_id: 11,
            result: Err(ServiceWorkerUpdateError {
                exception_name: "InvalidStateError".into(),
                message: "installing worker cannot update".into(),
            }),
        },
    };
    assert!(command.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 72,
        kind: IpcMessageKind::ServiceWorkerHostCommand(command.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostCommand(decoded_command) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert_eq!(decoded_command, command);

    let event = ServiceWorkerHostEventParams {
        registration_id: 7,
        event: ServiceWorkerHostEvent::ClientsMatchAllRequested {
            request_id: 12,
            include_uncontrolled: true,
            client_type: "window".into(),
        },
    };
    let decoded = roundtrip(IpcMessage {
        id: 73,
        kind: IpcMessageKind::ServiceWorkerHostEvent(event.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostEvent(decoded_event) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(decoded_event, event);

    let event = ServiceWorkerHostEventParams {
        registration_id: 7,
        event: ServiceWorkerHostEvent::UnregisterRequested { request_id: 14 },
    };
    assert!(event.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 78,
        kind: IpcMessageKind::ServiceWorkerHostEvent(event.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostEvent(decoded_event) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(decoded_event, event);

    let command = ServiceWorkerHostCommandParams {
        registration_id: 7,
        command: ServiceWorkerHostCommand::CompleteUnregister {
            request_id: 14,
            result: Ok(true),
        },
    };
    assert!(command.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 79,
        kind: IpcMessageKind::ServiceWorkerHostCommand(command.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostCommand(decoded_command) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert_eq!(decoded_command, command);

    let command = ServiceWorkerHostCommandParams {
        registration_id: 7,
        command: ServiceWorkerHostCommand::CompleteClientsMatchAll {
            request_id: 12,
            result: Ok(vec![ServiceWorkerClientInfoWire {
                id: "client-1".into(),
                url: "https://example.test/page".into(),
                client_type: "window".into(),
                frame_type: "auxiliary".into(),
                visibility_state: "visible".into(),
                focused: false,
            }]),
        },
    };
    assert!(command.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 74,
        kind: IpcMessageKind::ServiceWorkerHostCommand(command.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostCommand(decoded_command) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert_eq!(decoded_command, command);

    let event = ServiceWorkerHostEventParams {
        registration_id: 7,
        event: ServiceWorkerHostEvent::ClientsGetRequested {
            request_id: 13,
            client_id: "client-1".into(),
        },
    };
    assert!(event.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 76,
        kind: IpcMessageKind::ServiceWorkerHostEvent(event.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostEvent(decoded_event) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(decoded_event, event);

    let command = ServiceWorkerHostCommandParams {
        registration_id: 7,
        command: ServiceWorkerHostCommand::CompleteClientsGet {
            request_id: 13,
            result: Ok(Some(ServiceWorkerClientInfoWire {
                id: "client-1".into(),
                url: "https://example.test/page".into(),
                client_type: "window".into(),
                frame_type: "auxiliary".into(),
                visibility_state: "visible".into(),
                focused: false,
            })),
        },
    };
    assert!(command.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 77,
        kind: IpcMessageKind::ServiceWorkerHostCommand(command.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostCommand(decoded_command) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert_eq!(decoded_command, command);

    let emitted = ServiceWorkerHostEventParams {
        registration_id: 0,
        event: ServiceWorkerHostEvent::ClientMessagesEmitted {
            outbound: vec![ServiceWorkerMessage {
                data_json: "\"matched\"".into(),
                port_id: None,
                transferred_port_ids: Vec::new(),
                data_port_index: None,
                target_client_id: Some("client-1".into()),
            }],
        },
    };
    assert!(emitted.validate().is_ok(), "registration zero is a valid registry id");
    let decoded = roundtrip(IpcMessage {
        id: 75,
        kind: IpcMessageKind::ServiceWorkerHostEvent(emitted.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostEvent(decoded_event) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(decoded_event, emitted);
    assert!(
        ServiceWorkerHostEventParams {
            registration_id: 7,
            event: ServiceWorkerHostEvent::UnregisterRequested { request_id: 0 },
        }
        .validate()
        .is_err()
    );
    assert!(
        ServiceWorkerHostEventParams {
            registration_id: 7,
            event: ServiceWorkerHostEvent::ClientsMatchAllRequested {
                request_id: 12,
                include_uncontrolled: true,
                client_type: "invalid".into(),
            },
        }
        .validate()
        .is_err()
    );
    assert!(
        ServiceWorkerHostEventParams {
            registration_id: 7,
            event: ServiceWorkerHostEvent::ClientsGetRequested {
                request_id: 13,
                client_id: String::new(),
            },
        }
        .validate()
        .is_err()
    );
    assert!(
        ServiceWorkerHostCommandParams {
            registration_id: 7,
            command: ServiceWorkerHostCommand::CompleteClientsGet {
                request_id: 13,
                result: Ok(Some(ServiceWorkerClientInfoWire {
                    id: "client-1".into(),
                    url: "https://example.test/page".into(),
                    client_type: "window".into(),
                    frame_type: "detached".into(),
                    visibility_state: "visible".into(),
                    focused: false,
                })),
            },
        }
        .validate()
        .is_err()
    );
}

#[test]
fn service_worker_host_import_scripts_round_trips_and_validates() {
    let command = ServiceWorkerHostCommandParams {
        registration_id: 9,
        command: ServiceWorkerHostCommand::CompleteImportScripts {
            request_id: 3,
            result: Ok(vec!["globalThis.imported = true;".into()]),
        },
    };
    assert!(command.validate().is_ok());
    let decoded = roundtrip(IpcMessage {
        id: 56,
        kind: IpcMessageKind::ServiceWorkerHostCommand(command.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostCommand(decoded_command) = decoded.kind else {
        panic!("expected ServiceWorkerHostCommand");
    };
    assert_eq!(decoded_command, command);

    let event = ServiceWorkerHostEventParams {
        registration_id: 9,
        event: ServiceWorkerHostEvent::ImportScriptsRequested {
            request_id: 3,
            specifiers: vec!["./dependency.js".into()],
        },
    };
    let decoded = roundtrip(IpcMessage {
        id: 57,
        kind: IpcMessageKind::ServiceWorkerHostEvent(event.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostEvent(decoded_event) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(decoded_event, event);

    let module_event = ServiceWorkerHostEventParams {
        registration_id: 9,
        event: ServiceWorkerHostEvent::ModuleScriptsRequested {
            request_id: 4,
            referrer_url: "https://example.test/workers/sw.js".into(),
            specifiers: vec!["./dependency.js".into()],
        },
    };
    let decoded = roundtrip(IpcMessage {
        id: 58,
        kind: IpcMessageKind::ServiceWorkerHostEvent(module_event.clone()),
    });
    let IpcMessageKind::ServiceWorkerHostEvent(decoded_event) = decoded.kind else {
        panic!("expected ServiceWorkerHostEvent");
    };
    assert_eq!(decoded_event, module_event);

    assert!(
        ServiceWorkerHostCommandParams {
            registration_id: 9,
            command: ServiceWorkerHostCommand::CompleteImportScripts {
                request_id: 0,
                result: Ok(Vec::new()),
            },
        }
        .validate()
        .is_err()
    );
}
