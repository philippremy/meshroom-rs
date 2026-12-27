{
    "header": {
        "releaseVersion": "2026.1.0+develop",
        "fileVersion": "2.2"
    },
    "nodeDescriptions": {
        "CameraInit": {
            "13.1": {
                "inputs": {
                    "viewpoints": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "GroupAttribute",
                            "name": "viewpoint",
                            "items": {
                                "viewId": {
                                    "type": "IntParam",
                                    "value": -1
                                },
                                "poseId": {
                                    "type": "IntParam",
                                    "value": -1
                                },
                                "path": {
                                    "type": "File",
                                    "value": ""
                                },
                                "intrinsicId": {
                                    "type": "IntParam",
                                    "value": -1
                                },
                                "rigId": {
                                    "type": "IntParam",
                                    "value": -1
                                },
                                "subPoseId": {
                                    "type": "IntParam",
                                    "value": -1
                                },
                                "metadata": {
                                    "type": "StringParam",
                                    "value": ""
                                }
                            }
                        }
                    },
                    "intrinsics": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "GroupAttribute",
                            "name": "intrinsic",
                            "items": {
                                "intrinsicId": {
                                    "type": "IntParam",
                                    "value": -1
                                },
                                "useFocalLengthPrior": {
                                    "type": "BoolParam",
                                    "value": false
                                },
                                "focalLength": {
                                    "type": "FloatParam",
                                    "value": 1000.0
                                },
                                "pixelRatio": {
                                    "type": "FloatParam",
                                    "value": 1.0
                                },
                                "pixelRatioLocked": {
                                    "type": "BoolParam",
                                    "value": true
                                },
                                "scaleLocked": {
                                    "type": "BoolParam",
                                    "value": false
                                },
                                "offsetLocked": {
                                    "type": "BoolParam",
                                    "value": false
                                },
                                "distortionLocked": {
                                    "type": "BoolParam",
                                    "value": false
                                },
                                "type": {
                                    "type": "ChoiceParam",
                                    "value": "pinhole",
                                    "values": [
                                        "pinhole",
                                        "equidistant",
                                        "equirectangular"
                                    ]
                                },
                                "distortionType": {
                                    "type": "ChoiceParam",
                                    "value": "radialk3",
                                    "values": [
                                        "none",
                                        "radialk1",
                                        "radialk3",
                                        "radialk3pt",
                                        "brown",
                                        "fisheye4",
                                        "fisheye1"
                                    ]
                                },
                                "width": {
                                    "type": "IntParam",
                                    "value": 0
                                },
                                "height": {
                                    "type": "IntParam",
                                    "value": 0
                                },
                                "sensorWidth": {
                                    "type": "FloatParam",
                                    "value": 36.0
                                },
                                "sensorHeight": {
                                    "type": "FloatParam",
                                    "value": 24.0
                                },
                                "serialNumber": {
                                    "type": "StringParam",
                                    "value": ""
                                },
                                "principalPoint": {
                                    "type": "GroupAttribute",
                                    "name": "principalPoint",
                                    "items": {
                                        "x": {
                                            "type": "FloatParam",
                                            "value": 0.0
                                        },
                                        "y": {
                                            "type": "FloatParam",
                                            "value": 0.0
                                        }
                                    }
                                },
                                "initializationMode": {
                                    "type": "ChoiceParam",
                                    "value": "none",
                                    "values": [
                                        "calibrated",
                                        "estimated",
                                        "unknown",
                                        "none"
                                    ]
                                },
                                "distortionInitializationMode": {
                                    "type": "ChoiceParam",
                                    "value": "none",
                                    "values": [
                                        "calibrated",
                                        "estimated",
                                        "unknown",
                                        "none"
                                    ]
                                },
                                "distortionParams": {
                                    "type": "ListAttribute",
                                    "elementDesc": {
                                        "type": "FloatParam",
                                        "value": 0.0
                                    }
                                },
                                "undistortionOffset": {
                                    "type": "GroupAttribute",
                                    "name": "undistortionOffset",
                                    "items": {
                                        "x": {
                                            "type": "FloatParam",
                                            "value": 0.0
                                        },
                                        "y": {
                                            "type": "FloatParam",
                                            "value": 0.0
                                        }
                                    }
                                },
                                "undistortionParams": {
                                    "type": "ListAttribute",
                                    "elementDesc": {
                                        "type": "FloatParam",
                                        "value": 0.0
                                    }
                                },
                                "locked": {
                                    "type": "BoolParam",
                                    "value": false
                                }
                            }
                        }
                    },
                    "sensorDatabase": {
                        "type": "File",
                        "value": "${ALICEVISION_SENSOR_DB}"
                    },
                    "lensCorrectionProfileInfo": {
                        "type": "File",
                        "value": "${ALICEVISION_LENS_PROFILE_INFO}"
                    },
                    "lensCorrectionProfileSearchIgnoreCameraModel": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "defaultFieldOfView": {
                        "type": "FloatParam",
                        "value": 45.0
                    },
                    "groupCameraFallback": {
                        "type": "ChoiceParam",
                        "value": "folder",
                        "values": [
                            "global",
                            "folder",
                            "image"
                        ]
                    },
                    "rawColorInterpretation": {
                        "type": "ChoiceParam",
                        "value": "LibRawWhiteBalancing",
                        "values": [
                            "None",
                            "LibRawNoWhiteBalancing",
                            "LibRawWhiteBalancing",
                            "DCPLinearProcessing",
                            "DCPMetadata",
                            "Auto"
                        ]
                    },
                    "colorProfileDatabase": {
                        "type": "File",
                        "value": "${ALICEVISION_COLOR_PROFILE_DB}"
                    },
                    "errorOnMissingColorProfile": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "viewIdMethod": {
                        "type": "ChoiceParam",
                        "value": "metadata",
                        "values": [
                            "metadata",
                            "filename"
                        ]
                    },
                    "viewIdRegex": {
                        "type": "StringParam",
                        "value": ".*?(\\d+)"
                    },
                    "isSequence": {
                        "type": "BoolParam",
                        "value": false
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
                    "output": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/cameraInit.sfm"
                    }
                }
            }
        },
        "KeyframeSelection": {
            "5.2": {
                "inputs": {
                    "inputPaths": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "File",
                            "value": ""
                        }
                    },
                    "brands": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "File",
                            "value": ""
                        }
                    },
                    "models": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "File",
                            "value": ""
                        }
                    },
                    "mmFocals": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "FloatParam",
                            "value": 0.0
                        }
                    },
                    "sensorDbPath": {
                        "type": "File",
                        "value": "${ALICEVISION_SENSOR_DB}"
                    },
                    "maskPaths": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "File",
                            "value": ""
                        }
                    },
                    "selectionMethod": {
                        "type": "GroupAttribute",
                        "name": "selectionMethod",
                        "items": {
                            "useSmartSelection": {
                                "type": "BoolParam",
                                "value": true
                            },
                            "regularSelection": {
                                "type": "GroupAttribute",
                                "name": "regularSelection",
                                "items": {
                                    "minFrameStep": {
                                        "type": "IntParam",
                                        "value": 12
                                    },
                                    "maxFrameStep": {
                                        "type": "IntParam",
                                        "value": 0
                                    },
                                    "maxNbOutFrames": {
                                        "type": "IntParam",
                                        "value": 0
                                    }
                                }
                            },
                            "smartSelection": {
                                "type": "GroupAttribute",
                                "name": "smartSelection",
                                "items": {
                                    "pxDisplacement": {
                                        "type": "FloatParam",
                                        "value": 10.0
                                    },
                                    "minNbOutFrames": {
                                        "type": "IntParam",
                                        "value": 40
                                    },
                                    "maxNbOutFrames": {
                                        "type": "IntParam",
                                        "value": 2000
                                    },
                                    "rescaledWidthSharpness": {
                                        "type": "IntParam",
                                        "value": 720
                                    },
                                    "rescaledWidthFlow": {
                                        "type": "IntParam",
                                        "value": 720
                                    },
                                    "sharpnessWindowSize": {
                                        "type": "IntParam",
                                        "value": 200
                                    },
                                    "flowCellSize": {
                                        "type": "IntParam",
                                        "value": 90
                                    },
                                    "minBlockSize": {
                                        "type": "IntParam",
                                        "value": 10
                                    }
                                }
                            }
                        }
                    },
                    "renameKeyframes": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "outputExtension": {
                        "type": "ChoiceParam",
                        "value": "none",
                        "values": [
                            "none",
                            "exr",
                            "jpg",
                            "png"
                        ]
                    },
                    "storageDataType": {
                        "type": "ChoiceParam",
                        "value": "float",
                        "values": [
                            "float",
                            "half",
                            "halfFinite",
                            "auto"
                        ]
                    },
                    "randomSeed": {
                        "type": "IntParam",
                        "value": -1
                    },
                    "debugOptions": {
                        "type": "GroupAttribute",
                        "name": "debugOptions",
                        "items": {
                            "debugScores": {
                                "type": "GroupAttribute",
                                "name": "debugScores",
                                "items": {
                                    "exportScores": {
                                        "type": "BoolParam",
                                        "value": false
                                    },
                                    "csvFilename": {
                                        "type": "StringParam",
                                        "value": "scores.csv"
                                    },
                                    "exportSelectedFrames": {
                                        "type": "BoolParam",
                                        "value": false
                                    }
                                }
                            },
                            "opticalFlowVisualisation": {
                                "type": "GroupAttribute",
                                "name": "opticalFlowVisualisation",
                                "items": {
                                    "exportFlowVisualisation": {
                                        "type": "BoolParam",
                                        "value": false
                                    },
                                    "flowVisualisationOnly": {
                                        "type": "BoolParam",
                                        "value": false
                                    }
                                }
                            },
                            "skipSharpnessComputation": {
                                "type": "BoolParam",
                                "value": false
                            },
                            "skipSelection": {
                                "type": "BoolParam",
                                "value": false
                            }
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
                    "outputFolder": {
                        "type": "File",
                        "value": "{nodeCacheFolder}"
                    },
                    "outputSfMDataKeyframes": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/keyframes.sfm"
                    },
                    "outputSfMDataFrames": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/frames.sfm"
                    }
                }
            }
        },
        "LdrToHdrMerge": {
            "4.2": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "response": {
                        "type": "File",
                        "value": ""
                    },
                    "luminanceStatistics": {
                        "type": "File",
                        "value": ""
                    },
                    "userNbBrackets": {
                        "type": "IntParam",
                        "value": 0
                    },
                    "nbBrackets": {
                        "type": "IntParam",
                        "value": 0
                    },
                    "offsetRefBracketIndexEnabled": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "offsetRefBracketIndex": {
                        "type": "IntParam",
                        "value": 1
                    },
                    "meanTargetedLumaForMerging": {
                        "type": "FloatParam",
                        "value": 0.4
                    },
                    "minSignificantValue": {
                        "type": "FloatParam",
                        "value": 0.05
                    },
                    "maxSignificantValue": {
                        "type": "FloatParam",
                        "value": 0.995
                    },
                    "computeLightMasks": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "byPass": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "keepSourceImageName": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "fusionWeight": {
                        "type": "ChoiceParam",
                        "value": "gaussian",
                        "values": [
                            "gaussian",
                            "triangle",
                            "plateau"
                        ]
                    },
                    "channelQuantizationPower": {
                        "type": "IntParam",
                        "value": 10
                    },
                    "workingColorSpace": {
                        "type": "ChoiceParam",
                        "value": "AUTO",
                        "values": [
                            "AUTO",
                            "sRGB",
                            "rec709",
                            "Linear",
                            "ACES2065-1",
                            "ACEScg",
                            "Linear ARRI Wide Gamut 3",
                            "ARRI LogC3 (EI800)",
                            "Linear ARRI Wide Gamut 4",
                            "ARRI LogC4",
                            "Linear BMD WideGamut Gen5",
                            "BMDFilm WideGamut Gen5",
                            "CanonLog2 CinemaGamut D55",
                            "CanonLog3 CinemaGamut D55",
                            "Linear CinemaGamut D55",
                            "Linear V-Gamut",
                            "V-Log V-Gamut",
                            "Linear REDWideGamutRGB",
                            "Log3G10 REDWideGamutRGB",
                            "Linear Venice S-Gamut3.Cine",
                            "S-Log3 Venice S-Gamut3.Cine",
                            "no_conversion"
                        ]
                    },
                    "enableHighlight": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "highlightCorrectionFactor": {
                        "type": "FloatParam",
                        "value": 1.0
                    },
                    "highlightTargetLux": {
                        "type": "FloatParam",
                        "value": 120000.0
                    },
                    "storageDataType": {
                        "type": "ChoiceParam",
                        "value": "float",
                        "values": [
                            "float",
                            "half",
                            "halfFinite",
                            "auto"
                        ]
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
                    "outputFolder": {
                        "type": "File",
                        "value": "{nodeCacheFolder}"
                    },
                    "outSfMData": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/sfmData.sfm"
                    }
                }
            }
        },
        "LidarDecimating": {
            "1.0": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "errorLimit": {
                        "type": "FloatParam",
                        "value": 0.001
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
                    "output": {
                        "type": "File",
                        "value": "{nodeCacheFolder}"
                    },
                    "outputJson": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/scene.json"
                    }
                }
            }
        },
        "LidarMeshing": {
            "1.1": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "useBoundingBox": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "boundingBox": {
                        "type": "GroupAttribute",
                        "name": "boundingBox",
                        "items": {
                            "bboxTranslation": {
                                "type": "GroupAttribute",
                                "name": "bboxTranslation",
                                "items": {
                                    "x": {
                                        "type": "FloatParam",
                                        "value": 0.0
                                    },
                                    "y": {
                                        "type": "FloatParam",
                                        "value": 0.0
                                    },
                                    "z": {
                                        "type": "FloatParam",
                                        "value": 0.0
                                    }
                                }
                            },
                            "bboxRotation": {
                                "type": "GroupAttribute",
                                "name": "bboxRotation",
                                "items": {
                                    "x": {
                                        "type": "FloatParam",
                                        "value": 0.0
                                    },
                                    "y": {
                                        "type": "FloatParam",
                                        "value": 0.0
                                    },
                                    "z": {
                                        "type": "FloatParam",
                                        "value": 0.0
                                    }
                                }
                            },
                            "bboxScale": {
                                "type": "GroupAttribute",
                                "name": "bboxScale",
                                "items": {
                                    "x": {
                                        "type": "FloatParam",
                                        "value": 1.0
                                    },
                                    "y": {
                                        "type": "FloatParam",
                                        "value": 1.0
                                    },
                                    "z": {
                                        "type": "FloatParam",
                                        "value": 1.0
                                    }
                                }
                            }
                        }
                    },
                    "randomSeed": {
                        "type": "IntParam",
                        "value": -1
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
                    "output": {
                        "type": "File",
                        "value": "{nodeCacheFolder}"
                    },
                    "outputJson": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/scene.json"
                    }
                }
            }
        },
        "MaskProcessing": {
            "1.0": {
                "inputs": {
                    "inputs": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "File",
                            "value": ""
                        }
                    },
                    "operator": {
                        "type": "ChoiceParam",
                        "value": "and",
                        "values": [
                            "or",
                            "and",
                            "not"
                        ]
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
                    "output": {
                        "type": "File",
                        "value": "{nodeCacheFolder}"
                    },
                    "masks": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/*.exr"
                    }
                }
            }
        },
        "SfMMerge": {
            "3.1": {
                "inputs": {
                    "inputs": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "File",
                            "value": ""
                        }
                    },
                    "method": {
                        "type": "ChoiceParam",
                        "value": "simple_copy",
                        "values": [
                            "simple_copy",
                            "from_landmarks"
                        ]
                    },
                    "ignoreDuplicates": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "matchesFolders": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "File",
                            "value": ""
                        }
                    },
                    "describerTypes": {
                        "type": "ChoiceParam",
                        "value": [
                            "dspsift"
                        ],
                        "values": [
                            "sift",
                            "sift_float",
                            "sift_upright",
                            "dspsift",
                            "akaze",
                            "akaze_liop",
                            "akaze_mldb",
                            "cctag3",
                            "cctag4",
                            "sift_ocv",
                            "akaze_ocv",
                            "tag16h5",
                            "survey",
                            "roma",
                            "unknown"
                        ],
                        "exclusive": false
                    },
                    "fileExt": {
                        "type": "ChoiceParam",
                        "value": "usda",
                        "values": [
                            "abc",
                            "sfm",
                            "json",
                            "usda"
                        ]
                    },
                    "randomSeed": {
                        "type": "IntParam",
                        "value": 5489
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
                    "output": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/sfmData.{fileExtValue}"
                    }
                }
            }
        },
        "Split360Images": {
            "3.0": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "splitMode": {
                        "type": "ChoiceParam",
                        "value": "equirectangular",
                        "values": [
                            "equirectangular",
                            "dualfisheye"
                        ]
                    },
                    "dualFisheyeGroup": {
                        "type": "GroupAttribute",
                        "name": "dualFisheyeGroup",
                        "items": {
                            "dualFisheyeOffsetPresetX": {
                                "type": "ChoiceParam",
                                "value": "center",
                                "values": [
                                    "center",
                                    "left",
                                    "right"
                                ]
                            },
                            "dualFisheyeOffsetPresetY": {
                                "type": "ChoiceParam",
                                "value": "center",
                                "values": [
                                    "center",
                                    "top",
                                    "bottom"
                                ]
                            },
                            "dualFisheyeCameraModel": {
                                "type": "ChoiceParam",
                                "value": "fisheye4",
                                "values": [
                                    "fisheye4",
                                    "equidistant_r3"
                                ]
                            }
                        }
                    },
                    "equirectangularGroup": {
                        "type": "GroupAttribute",
                        "name": "equirectangularGroup",
                        "items": {
                            "equirectangularNbSplits": {
                                "type": "IntParam",
                                "value": 2
                            },
                            "equirectangularSplitResolution": {
                                "type": "IntParam",
                                "value": 1200
                            },
                            "equirectangularPreviewMode": {
                                "type": "BoolParam",
                                "value": false
                            },
                            "fov": {
                                "type": "FloatParam",
                                "value": 110.0
                            }
                        }
                    },
                    "extension": {
                        "type": "ChoiceParam",
                        "value": "",
                        "values": [
                            "",
                            "exr",
                            "jpg",
                            "tiff",
                            "png"
                        ]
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
                    "output": {
                        "type": "File",
                        "value": "{nodeCacheFolder}"
                    },
                    "outSfMData": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/rig.sfm"
                    }
                }
            }
        }
    },
    "graph": {
        "CameraInit_1": {
            "nodeType": "CameraInit",
            "version": "13.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 5,
                "split": 1
            },
            "uid": "b93f985e2f3d32c43d45d0be6ba4e701d99e9760",
            "inputs": {
                "viewpoints": [
                    {
                        "viewId": -1,
                        "poseId": -1,
                        "path": "/x/0.jpg",
                        "intrinsicId": -1,
                        "rigId": -1,
                        "subPoseId": -1,
                        "metadata": ""
                    },
                    {
                        "viewId": -1,
                        "poseId": -1,
                        "path": "/x/1.jpg",
                        "intrinsicId": -1,
                        "rigId": -1,
                        "subPoseId": -1,
                        "metadata": ""
                    },
                    {
                        "viewId": -1,
                        "poseId": -1,
                        "path": "/x/2.jpg",
                        "intrinsicId": -1,
                        "rigId": -1,
                        "subPoseId": -1,
                        "metadata": ""
                    },
                    {
                        "viewId": -1,
                        "poseId": -1,
                        "path": "/x/3.jpg",
                        "intrinsicId": -1,
                        "rigId": -1,
                        "subPoseId": -1,
                        "metadata": ""
                    },
                    {
                        "viewId": -1,
                        "poseId": -1,
                        "path": "/x/4.jpg",
                        "intrinsicId": -1,
                        "rigId": -1,
                        "subPoseId": -1,
                        "metadata": ""
                    }
                ],
                "intrinsics": [],
                "sensorDatabase": "${ALICEVISION_SENSOR_DB}",
                "lensCorrectionProfileInfo": "${ALICEVISION_LENS_PROFILE_INFO}",
                "lensCorrectionProfileSearchIgnoreCameraModel": true,
                "defaultFieldOfView": 45.0,
                "groupCameraFallback": "folder",
                "rawColorInterpretation": "LibRawWhiteBalancing",
                "colorProfileDatabase": "${ALICEVISION_COLOR_PROFILE_DB}",
                "errorOnMissingColorProfile": true,
                "viewIdMethod": "metadata",
                "viewIdRegex": ".*?(\\d+)",
                "isSequence": false,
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
                "output": "{nodeCacheFolder}/cameraInit.sfm"
            }
        },
        "CameraInit_2": {
            "nodeType": "CameraInit",
            "version": "13.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 2,
                "split": 1
            },
            "uid": "6687caca65103b33fb02eb35508764445856416e",
            "inputs": {
                "viewpoints": [
                    {
                        "viewId": -1,
                        "poseId": -1,
                        "path": "/y/0.jpg",
                        "intrinsicId": -1,
                        "rigId": -1,
                        "subPoseId": -1,
                        "metadata": ""
                    },
                    {
                        "viewId": -1,
                        "poseId": -1,
                        "path": "/y/1.jpg",
                        "intrinsicId": -1,
                        "rigId": -1,
                        "subPoseId": -1,
                        "metadata": ""
                    }
                ],
                "intrinsics": [],
                "sensorDatabase": "${ALICEVISION_SENSOR_DB}",
                "lensCorrectionProfileInfo": "${ALICEVISION_LENS_PROFILE_INFO}",
                "lensCorrectionProfileSearchIgnoreCameraModel": true,
                "defaultFieldOfView": 45.0,
                "groupCameraFallback": "folder",
                "rawColorInterpretation": "LibRawWhiteBalancing",
                "colorProfileDatabase": "${ALICEVISION_COLOR_PROFILE_DB}",
                "errorOnMissingColorProfile": true,
                "viewIdMethod": "metadata",
                "viewIdRegex": ".*?(\\d+)",
                "isSequence": false,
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
                "output": "{nodeCacheFolder}/cameraInit.sfm"
            }
        },
        "KeyframeSelection_1": {
            "nodeType": "KeyframeSelection",
            "version": "5.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "93d00fc05964054f9beeb83181c2c65ffa4552bb",
            "inputs": {
                "inputPaths": [
                    "{CameraInit_1.output}",
                    ""
                ],
                "brands": [],
                "models": [],
                "mmFocals": [],
                "sensorDbPath": "${ALICEVISION_SENSOR_DB}",
                "maskPaths": [],
                "selectionMethod": {
                    "useSmartSelection": true,
                    "regularSelection": {
                        "minFrameStep": 12,
                        "maxFrameStep": 0,
                        "maxNbOutFrames": 0
                    },
                    "smartSelection": {
                        "pxDisplacement": 10.0,
                        "minNbOutFrames": 40,
                        "maxNbOutFrames": 4,
                        "rescaledWidthSharpness": 720,
                        "rescaledWidthFlow": 720,
                        "sharpnessWindowSize": 200,
                        "flowCellSize": 90,
                        "minBlockSize": 10
                    }
                },
                "renameKeyframes": false,
                "outputExtension": "none",
                "storageDataType": "float",
                "randomSeed": -1,
                "debugOptions": {
                    "debugScores": {
                        "exportScores": false,
                        "csvFilename": "scores.csv",
                        "exportSelectedFrames": false
                    },
                    "opticalFlowVisualisation": {
                        "exportFlowVisualisation": false,
                        "flowVisualisationOnly": false
                    },
                    "skipSharpnessComputation": false,
                    "skipSelection": false
                },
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
                "outputFolder": "{nodeCacheFolder}",
                "outputSfMDataKeyframes": "{nodeCacheFolder}/keyframes.sfm",
                "outputSfMDataFrames": "{nodeCacheFolder}/frames.sfm"
            }
        },
        "KeyframeSelection_2": {
            "nodeType": "KeyframeSelection",
            "version": "5.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "17bf15a1ef37e143090fcaae791711b2d2472ef5",
            "inputs": {
                "inputPaths": [
                    "{CameraInit_1.output}",
                    ""
                ],
                "brands": [],
                "models": [],
                "mmFocals": [],
                "sensorDbPath": "${ALICEVISION_SENSOR_DB}",
                "maskPaths": [],
                "selectionMethod": {
                    "useSmartSelection": false,
                    "regularSelection": {
                        "minFrameStep": 12,
                        "maxFrameStep": 0,
                        "maxNbOutFrames": 3
                    },
                    "smartSelection": {
                        "pxDisplacement": 10.0,
                        "minNbOutFrames": 40,
                        "maxNbOutFrames": 4,
                        "rescaledWidthSharpness": 720,
                        "rescaledWidthFlow": 720,
                        "sharpnessWindowSize": 200,
                        "flowCellSize": 90,
                        "minBlockSize": 10
                    }
                },
                "renameKeyframes": false,
                "outputExtension": "none",
                "storageDataType": "float",
                "randomSeed": -1,
                "debugOptions": {
                    "debugScores": {
                        "exportScores": false,
                        "csvFilename": "scores.csv",
                        "exportSelectedFrames": false
                    },
                    "opticalFlowVisualisation": {
                        "exportFlowVisualisation": false,
                        "flowVisualisationOnly": false
                    },
                    "skipSharpnessComputation": false,
                    "skipSelection": false
                },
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
                "outputFolder": "{nodeCacheFolder}",
                "outputSfMDataKeyframes": "{nodeCacheFolder}/keyframes.sfm",
                "outputSfMDataFrames": "{nodeCacheFolder}/frames.sfm"
            }
        },
        "KeyframeSelection_3": {
            "nodeType": "KeyframeSelection",
            "version": "5.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9f6555fb96ef07a7228340da613f31fcc594801f",
            "inputs": {
                "inputPaths": [
                    "",
                    ""
                ],
                "brands": [],
                "models": [],
                "mmFocals": [],
                "sensorDbPath": "${ALICEVISION_SENSOR_DB}",
                "maskPaths": [],
                "selectionMethod": {
                    "useSmartSelection": false,
                    "regularSelection": {
                        "minFrameStep": 12,
                        "maxFrameStep": 0,
                        "maxNbOutFrames": 3
                    },
                    "smartSelection": {
                        "pxDisplacement": 10.0,
                        "minNbOutFrames": 40,
                        "maxNbOutFrames": 4,
                        "rescaledWidthSharpness": 720,
                        "rescaledWidthFlow": 720,
                        "sharpnessWindowSize": 200,
                        "flowCellSize": 90,
                        "minBlockSize": 10
                    }
                },
                "renameKeyframes": false,
                "outputExtension": "none",
                "storageDataType": "float",
                "randomSeed": -1,
                "debugOptions": {
                    "debugScores": {
                        "exportScores": false,
                        "csvFilename": "scores.csv",
                        "exportSelectedFrames": false
                    },
                    "opticalFlowVisualisation": {
                        "exportFlowVisualisation": false,
                        "flowVisualisationOnly": false
                    },
                    "skipSharpnessComputation": false,
                    "skipSelection": false
                },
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
                "outputFolder": "{nodeCacheFolder}",
                "outputSfMDataKeyframes": "{nodeCacheFolder}/keyframes.sfm",
                "outputSfMDataFrames": "{nodeCacheFolder}/frames.sfm"
            }
        },
        "KeyframeSelection_4": {
            "nodeType": "KeyframeSelection",
            "version": "5.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "e60a3fbc3684dda2e8ea761563386122a7798050",
            "inputs": {
                "inputPaths": [
                    "{CameraInit_1.output}",
                    ""
                ],
                "brands": [],
                "models": [],
                "mmFocals": [],
                "sensorDbPath": "${ALICEVISION_SENSOR_DB}",
                "maskPaths": [],
                "selectionMethod": {
                    "useSmartSelection": false,
                    "regularSelection": {
                        "minFrameStep": 12,
                        "maxFrameStep": 0,
                        "maxNbOutFrames": 0
                    },
                    "smartSelection": {
                        "pxDisplacement": 10.0,
                        "minNbOutFrames": 40,
                        "maxNbOutFrames": 4,
                        "rescaledWidthSharpness": 720,
                        "rescaledWidthFlow": 720,
                        "sharpnessWindowSize": 200,
                        "flowCellSize": 90,
                        "minBlockSize": 10
                    }
                },
                "renameKeyframes": false,
                "outputExtension": "none",
                "storageDataType": "float",
                "randomSeed": -1,
                "debugOptions": {
                    "debugScores": {
                        "exportScores": false,
                        "csvFilename": "scores.csv",
                        "exportSelectedFrames": false
                    },
                    "opticalFlowVisualisation": {
                        "exportFlowVisualisation": false,
                        "flowVisualisationOnly": false
                    },
                    "skipSharpnessComputation": false,
                    "skipSelection": false
                },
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
                "outputFolder": "{nodeCacheFolder}",
                "outputSfMDataKeyframes": "{nodeCacheFolder}/keyframes.sfm",
                "outputSfMDataFrames": "{nodeCacheFolder}/frames.sfm"
            }
        },
        "KeyframeSelection_5": {
            "nodeType": "KeyframeSelection",
            "version": "5.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "ad5fd9e81bd6725aa34ed7899da0b8dc5c5b2f7d",
            "inputs": {
                "inputPaths": [
                    "",
                    ""
                ],
                "brands": [],
                "models": [],
                "mmFocals": [],
                "sensorDbPath": "${ALICEVISION_SENSOR_DB}",
                "maskPaths": [],
                "selectionMethod": {
                    "useSmartSelection": true,
                    "regularSelection": {
                        "minFrameStep": 12,
                        "maxFrameStep": 0,
                        "maxNbOutFrames": 0
                    },
                    "smartSelection": {
                        "pxDisplacement": 10.0,
                        "minNbOutFrames": 40,
                        "maxNbOutFrames": 4,
                        "rescaledWidthSharpness": 720,
                        "rescaledWidthFlow": 720,
                        "sharpnessWindowSize": 200,
                        "flowCellSize": 90,
                        "minBlockSize": 10
                    }
                },
                "renameKeyframes": false,
                "outputExtension": "none",
                "storageDataType": "float",
                "randomSeed": -1,
                "debugOptions": {
                    "debugScores": {
                        "exportScores": false,
                        "csvFilename": "scores.csv",
                        "exportSelectedFrames": false
                    },
                    "opticalFlowVisualisation": {
                        "exportFlowVisualisation": false,
                        "flowVisualisationOnly": false
                    },
                    "skipSharpnessComputation": false,
                    "skipSelection": false
                },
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
                "outputFolder": "{nodeCacheFolder}",
                "outputSfMDataKeyframes": "{nodeCacheFolder}/keyframes.sfm",
                "outputSfMDataFrames": "{nodeCacheFolder}/frames.sfm"
            }
        },
        "LdrToHdrMerge_1": {
            "nodeType": "LdrToHdrMerge",
            "version": "4.2",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 2,
                "size": 0,
                "split": 0
            },
            "uid": "b56b7127467ad17030225dfd58bce5ecdad04749",
            "inputs": {
                "input": "OUT/views.sfm",
                "response": "",
                "luminanceStatistics": "",
                "userNbBrackets": 0,
                "nbBrackets": 0,
                "offsetRefBracketIndexEnabled": false,
                "offsetRefBracketIndex": 1,
                "meanTargetedLumaForMerging": 0.4,
                "minSignificantValue": 0.05,
                "maxSignificantValue": 0.995,
                "computeLightMasks": false,
                "byPass": false,
                "keepSourceImageName": false,
                "fusionWeight": "gaussian",
                "channelQuantizationPower": 10,
                "workingColorSpace": "AUTO",
                "enableHighlight": false,
                "highlightCorrectionFactor": 1.0,
                "highlightTargetLux": 120000.0,
                "storageDataType": "float",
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
                "outputFolder": "{nodeCacheFolder}",
                "outSfMData": "{nodeCacheFolder}/sfmData.sfm"
            }
        },
        "LidarDecimating_1": {
            "nodeType": "LidarDecimating",
            "version": "1.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 1,
                "size": 0,
                "split": 0
            },
            "uid": "27c9114542998b0ede6171df7e8d3d5b6fbb2c8a",
            "inputs": {
                "input": "OUT/views.sfm",
                "errorLimit": 0.001,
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
                "output": "{nodeCacheFolder}",
                "outputJson": "{nodeCacheFolder}/scene.json"
            }
        },
        "LidarMeshing_1": {
            "nodeType": "LidarMeshing",
            "version": "1.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 1,
                "size": 0,
                "split": 0
            },
            "uid": "4fc1b8f0ea6d31ecdaf4d69ce8dee5c99b727f05",
            "inputs": {
                "input": "OUT/list.json",
                "useBoundingBox": false,
                "boundingBox": {
                    "bboxTranslation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "bboxRotation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "bboxScale": {
                        "x": 1.0,
                        "y": 1.0,
                        "z": 1.0
                    }
                },
                "randomSeed": -1,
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
                "output": "{nodeCacheFolder}",
                "outputJson": "{nodeCacheFolder}/scene.json"
            }
        },
        "MaskProcessing_1": {
            "nodeType": "MaskProcessing",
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
            "uid": "24b77c7a59dcf68403059d00e09308c09cd714cd",
            "inputs": {
                "inputs": [
                    "{CameraInit_1.output}",
                    "/somewhere"
                ],
                "operator": "and",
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
                "output": "{nodeCacheFolder}",
                "masks": "{nodeCacheFolder}/*.exr"
            }
        },
        "SfMMerge_1": {
            "nodeType": "SfMMerge",
            "version": "3.1",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "79970336cd3347755af324a83e964b0efbf6ff29",
            "inputs": {
                "inputs": [
                    "{CameraInit_1.output}",
                    "{CameraInit_2.output}"
                ],
                "method": "simple_copy",
                "ignoreDuplicates": false,
                "matchesFolders": [],
                "describerTypes": [
                    "dspsift"
                ],
                "fileExt": "usda",
                "randomSeed": 5489,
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
                "output": "{nodeCacheFolder}/sfmData.{fileExtValue}"
            }
        },
        "Split360Images_1": {
            "nodeType": "Split360Images",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "acbb674473f2092ae3ea2572761b73c48edee864",
            "inputs": {
                "input": "{CameraInit_1.output}",
                "splitMode": "equirectangular",
                "dualFisheyeGroup": {
                    "dualFisheyeOffsetPresetX": "center",
                    "dualFisheyeOffsetPresetY": "center",
                    "dualFisheyeCameraModel": "fisheye4"
                },
                "equirectangularGroup": {
                    "equirectangularNbSplits": 4,
                    "equirectangularSplitResolution": 1200,
                    "equirectangularPreviewMode": false,
                    "fov": 110.0
                },
                "extension": "",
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
                "output": "{nodeCacheFolder}",
                "outSfMData": "{nodeCacheFolder}/rig.sfm"
            }
        },
        "Split360Images_2": {
            "nodeType": "Split360Images",
            "version": "3.0",
            "position": [
                0,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "31abdc9887585b75758d79522bf24785d623c7c8",
            "inputs": {
                "input": "{CameraInit_2.output}",
                "splitMode": "dualfisheye",
                "dualFisheyeGroup": {
                    "dualFisheyeOffsetPresetX": "center",
                    "dualFisheyeOffsetPresetY": "center",
                    "dualFisheyeCameraModel": "fisheye4"
                },
                "equirectangularGroup": {
                    "equirectangularNbSplits": 2,
                    "equirectangularSplitResolution": 1200,
                    "equirectangularPreviewMode": false,
                    "fov": 110.0
                },
                "extension": "",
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
                "output": "{nodeCacheFolder}",
                "outSfMData": "{nodeCacheFolder}/rig.sfm"
            }
        }
    }
}