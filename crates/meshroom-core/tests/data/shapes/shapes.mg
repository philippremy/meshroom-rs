{
    "header": {
        "releaseVersion": "2026.1.0+develop",
        "fileVersion": "2.2"
    },
    "nodeDescriptions": {
        "MeshResection": {
            "1.0": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "mesh": {
                        "type": "File",
                        "value": ""
                    },
                    "observations": {
                        "type": "ShapeList",
                        "shape": {
                            "type": "SurveyPoint",
                            "name": "point",
                            "keyable": true
                        }
                    },
                    "verboseLevel": {
                        "type": "ChoiceParam",
                        "value": "info",
                        "values": [
                            "fatal",
                            "error",
                            "warning",
                            "info",
                            "debug",
                            "trace"
                        ]
                    }
                },
                "outputs": {
                    "json": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/output.json"
                    },
                    "output": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/output.usda"
                    }
                }
            }
        }
    },
    "graph": {
        "MeshResection_1": {
            "nodeType": "MeshResection",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "b9ef177bfd6b5984804bc5a47bff7c12c374c39b",
            "inputs": {
                "input": "",
                "mesh": "",
                "observations": [
                    {
                        "userName": "corner",
                        "userColor": "#2a82da",
                        "geometry": {
                            "X": {
                                "12": 2.5,
                                "7": -1.0
                            },
                            "Y": {
                                "12": 2.5,
                                "7": -1.0
                            },
                            "Z": {
                                "12": 2.5,
                                "7": -1.0
                            },
                            "x": {
                                "12": 2.5,
                                "7": -1.0
                            },
                            "y": {
                                "12": 2.5,
                                "7": -1.0
                            },
                            "ex": {
                                "12": NaN
                            },
                            "ey": {
                                "12": 0.25
                            },
                            "picked3d": {
                                "12": true,
                                "7": true
                            },
                            "picked2d": {}
                        }
                    },
                    {
                        "userName": "",
                        "userColor": "#ff0000",
                        "geometry": {
                            "X": {
                                "3": 5.0
                            },
                            "Y": {
                                "3": 5.0
                            },
                            "Z": {
                                "3": 5.0
                            },
                            "x": {
                                "3": 5.0
                            },
                            "y": {
                                "3": 5.0
                            },
                            "ex": {
                                "3": NaN
                            },
                            "ey": {
                                "3": 0.25
                            },
                            "picked3d": {
                                "3": true
                            },
                            "picked2d": {}
                        }
                    },
                    {
                        "userName": "",
                        "userColor": "#2a82da",
                        "geometry": {
                            "X": {},
                            "Y": {},
                            "Z": {},
                            "x": {},
                            "y": {},
                            "ex": {},
                            "ey": {},
                            "picked3d": {},
                            "picked2d": {}
                        }
                    }
                ],
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "json": "{nodeCacheFolder}/output.json",
                "output": "{nodeCacheFolder}/output.usda"
            }
        }
    }
}