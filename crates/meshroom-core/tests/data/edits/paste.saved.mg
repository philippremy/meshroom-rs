{
    "header": {
        "releaseVersion": "2026.1.0+develop",
        "fileVersion": "2.2",
        "sourceTemplate": {
            "name": "photogrammetry",
            "plugin": null
        }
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
        "DepthMap": {
            "5.1": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "imagesFolder": {
                        "type": "File",
                        "value": ""
                    },
                    "downscale": {
                        "type": "ChoiceParam",
                        "value": 2,
                        "values": [
                            1,
                            2,
                            4,
                            8,
                            16
                        ]
                    },
                    "minViewAngle": {
                        "type": "FloatParam",
                        "value": 2.0
                    },
                    "maxViewAngle": {
                        "type": "FloatParam",
                        "value": 70.0
                    },
                    "tiling": {
                        "type": "GroupAttribute",
                        "name": "tiling",
                        "items": {
                            "tileBufferWidth": {
                                "type": "IntParam",
                                "value": 1024
                            },
                            "tileBufferHeight": {
                                "type": "IntParam",
                                "value": 1024
                            },
                            "tilePadding": {
                                "type": "IntParam",
                                "value": 64
                            },
                            "autoAdjustSmallImage": {
                                "type": "BoolParam",
                                "value": true
                            }
                        }
                    },
                    "chooseTCamsPerTile": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "maxTCams": {
                        "type": "IntParam",
                        "value": 10
                    },
                    "sgm": {
                        "type": "GroupAttribute",
                        "name": "sgm",
                        "items": {
                            "sgmScale": {
                                "type": "IntParam",
                                "value": 2
                            },
                            "sgmStepXY": {
                                "type": "IntParam",
                                "value": 2
                            },
                            "sgmStepZ": {
                                "type": "IntParam",
                                "value": -1
                            },
                            "sgmMaxTCamsPerTile": {
                                "type": "IntParam",
                                "value": 4
                            },
                            "sgmWSH": {
                                "type": "IntParam",
                                "value": 4
                            },
                            "sgmUseSfmSeeds": {
                                "type": "BoolParam",
                                "value": true
                            },
                            "sgmSeedsRangeInflate": {
                                "type": "FloatParam",
                                "value": 0.2
                            },
                            "sgmDepthThicknessInflate": {
                                "type": "FloatParam",
                                "value": 0.0
                            },
                            "sgmMaxSimilarity": {
                                "type": "FloatParam",
                                "value": 1.0
                            },
                            "sgmGammaC": {
                                "type": "FloatParam",
                                "value": 5.5
                            },
                            "sgmGammaP": {
                                "type": "FloatParam",
                                "value": 8.0
                            },
                            "sgmP1": {
                                "type": "FloatParam",
                                "value": 10.0
                            },
                            "sgmP2Weighting": {
                                "type": "FloatParam",
                                "value": 100.0
                            },
                            "sgmMaxDepths": {
                                "type": "IntParam",
                                "value": 1500
                            },
                            "sgmDepthListPerTile": {
                                "type": "BoolParam",
                                "value": true
                            },
                            "sgmUseConsistentScale": {
                                "type": "BoolParam",
                                "value": false
                            }
                        }
                    },
                    "refine": {
                        "type": "GroupAttribute",
                        "name": "refine",
                        "items": {
                            "refineEnabled": {
                                "type": "BoolParam",
                                "value": true
                            },
                            "refineScale": {
                                "type": "IntParam",
                                "value": 1
                            },
                            "refineStepXY": {
                                "type": "IntParam",
                                "value": 1
                            },
                            "refineMaxTCamsPerTile": {
                                "type": "IntParam",
                                "value": 4
                            },
                            "refineSubsampling": {
                                "type": "IntParam",
                                "value": 10
                            },
                            "refineHalfNbDepths": {
                                "type": "IntParam",
                                "value": 15
                            },
                            "refineWSH": {
                                "type": "IntParam",
                                "value": 3
                            },
                            "refineSigma": {
                                "type": "FloatParam",
                                "value": 15.0
                            },
                            "refineGammaC": {
                                "type": "FloatParam",
                                "value": 15.5
                            },
                            "refineGammaP": {
                                "type": "FloatParam",
                                "value": 8.0
                            },
                            "refineInterpolateMiddleDepth": {
                                "type": "BoolParam",
                                "value": false
                            },
                            "refineUseConsistentScale": {
                                "type": "BoolParam",
                                "value": false
                            }
                        }
                    },
                    "colorOptimization": {
                        "type": "GroupAttribute",
                        "name": "colorOptimization",
                        "items": {
                            "colorOptimizationEnabled": {
                                "type": "BoolParam",
                                "value": true
                            },
                            "colorOptimizationNbIterations": {
                                "type": "IntParam",
                                "value": 100
                            }
                        }
                    },
                    "customPatchPattern": {
                        "type": "GroupAttribute",
                        "name": "customPatchPattern",
                        "items": {
                            "sgmUseCustomPatchPattern": {
                                "type": "BoolParam",
                                "value": false
                            },
                            "refineUseCustomPatchPattern": {
                                "type": "BoolParam",
                                "value": false
                            },
                            "customPatchPatternSubparts": {
                                "type": "ListAttribute",
                                "elementDesc": {
                                    "type": "GroupAttribute",
                                    "name": "customPatchPatternSubpart",
                                    "items": {
                                        "customPatchPatternSubpartType": {
                                            "type": "ChoiceParam",
                                            "value": "full",
                                            "values": [
                                                "full",
                                                "circle"
                                            ]
                                        },
                                        "customPatchPatternSubpartRadius": {
                                            "type": "FloatParam",
                                            "value": 2.5
                                        },
                                        "customPatchPatternSubpartNbCoords": {
                                            "type": "IntParam",
                                            "value": 12
                                        },
                                        "customPatchPatternSubpartLevel": {
                                            "type": "IntParam",
                                            "value": 0
                                        },
                                        "customPatchPatternSubpartWeight": {
                                            "type": "FloatParam",
                                            "value": 1.0
                                        }
                                    }
                                }
                            },
                            "customPatchPatternGroupSubpartsPerLevel": {
                                "type": "BoolParam",
                                "value": false
                            }
                        }
                    },
                    "intermediateResults": {
                        "type": "GroupAttribute",
                        "name": "intermediateResults",
                        "items": {
                            "exportIntermediateDepthSimMaps": {
                                "type": "BoolParam",
                                "value": false
                            },
                            "exportIntermediateNormalMaps": {
                                "type": "BoolParam",
                                "value": false
                            },
                            "exportIntermediateVolumes": {
                                "type": "BoolParam",
                                "value": false
                            },
                            "exportIntermediateCrossVolumes": {
                                "type": "BoolParam",
                                "value": false
                            },
                            "exportIntermediateTopographicCutVolumes": {
                                "type": "BoolParam",
                                "value": false
                            },
                            "exportIntermediateVolume9pCsv": {
                                "type": "BoolParam",
                                "value": false
                            },
                            "exportTilePattern": {
                                "type": "BoolParam",
                                "value": false
                            }
                        }
                    },
                    "nbGPUs": {
                        "type": "IntParam",
                        "value": 0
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
                    "depth": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/<VIEW_ID>_depthMap.exr"
                    },
                    "sim": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/<VIEW_ID>_simMap.exr"
                    },
                    "tilePattern": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/<VIEW_ID>_tilePattern.obj"
                    },
                    "depthSgm": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/<VIEW_ID>_depthMap_sgm.exr"
                    },
                    "depthSgmUpscaled": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/<VIEW_ID>_depthMap_sgmUpscaled.exr"
                    },
                    "depthRefined": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/<VIEW_ID>_depthMap_refinedFused.exr"
                    }
                }
            }
        },
        "DepthMapFilter": {
            "4.0": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "depthMapsFolder": {
                        "type": "File",
                        "value": ""
                    },
                    "minViewAngle": {
                        "type": "FloatParam",
                        "value": 2.0
                    },
                    "maxViewAngle": {
                        "type": "FloatParam",
                        "value": 70.0
                    },
                    "nNearestCams": {
                        "type": "IntParam",
                        "value": 10
                    },
                    "minNumOfConsistentCams": {
                        "type": "IntParam",
                        "value": 3
                    },
                    "minNumOfConsistentCamsWithLowSimilarity": {
                        "type": "IntParam",
                        "value": 4
                    },
                    "pixToleranceFactor": {
                        "type": "FloatParam",
                        "value": 2.0
                    },
                    "pixSizeBall": {
                        "type": "IntParam",
                        "value": 0
                    },
                    "pixSizeBallWithLowSimilarity": {
                        "type": "IntParam",
                        "value": 0
                    },
                    "computeNormalMaps": {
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
                        "value": "{nodeCacheFolder}"
                    },
                    "depth": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/<VIEW_ID>_depthMap.exr"
                    },
                    "sim": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/<VIEW_ID>_simMap.exr"
                    },
                    "normal": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/<VIEW_ID>_normalMap.exr"
                    }
                }
            }
        },
        "ExportImages": {
            "1.1": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "target": {
                        "type": "File",
                        "value": ""
                    },
                    "masksFolders": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "File",
                            "value": ""
                        }
                    },
                    "outputFileType": {
                        "type": "ChoiceParam",
                        "value": "exr",
                        "values": [
                            "jpg",
                            "png",
                            "tif",
                            "exr"
                        ]
                    },
                    "evCorrection": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "exportFullROD": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "namingMode": {
                        "type": "ChoiceParam",
                        "value": "viewid",
                        "values": [
                            "viewid",
                            "frameid",
                            "keep"
                        ]
                    },
                    "maskExtension": {
                        "type": "ChoiceParam",
                        "value": "png",
                        "values": [
                            "exr",
                            "jpg",
                            "png"
                        ]
                    },
                    "storageDataType": {
                        "type": "ChoiceParam",
                        "value": "halfFinite",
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
                    "output": {
                        "type": "File",
                        "value": "{nodeCacheFolder}"
                    },
                    "undistorted": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/<VIEW_ID>.{outputFileTypeValue}"
                    },
                    "outputSfMData": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/sfm.usda"
                    }
                }
            }
        },
        "FeatureExtraction": {
            "1.3": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "masksFolder": {
                        "type": "File",
                        "value": ""
                    },
                    "maskExtension": {
                        "type": "ChoiceParam",
                        "value": "png",
                        "values": [
                            "png",
                            "exr",
                            "jpg"
                        ]
                    },
                    "maskInvert": {
                        "type": "BoolParam",
                        "value": false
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
                    "describerPreset": {
                        "type": "ChoiceParam",
                        "value": "normal",
                        "values": [
                            "low",
                            "medium",
                            "normal",
                            "high",
                            "ultra",
                            "custom"
                        ]
                    },
                    "maxNbFeatures": {
                        "type": "IntParam",
                        "value": 0
                    },
                    "describerQuality": {
                        "type": "ChoiceParam",
                        "value": "normal",
                        "values": [
                            "low",
                            "medium",
                            "normal",
                            "high",
                            "ultra"
                        ]
                    },
                    "contrastFiltering": {
                        "type": "ChoiceParam",
                        "value": "GridSort",
                        "values": [
                            "Static",
                            "AdaptiveToMedianVariance",
                            "NoFiltering",
                            "GridSortOctaves",
                            "GridSort",
                            "GridSortScaleSteps",
                            "GridSortOctaveSteps",
                            "NonExtremaFiltering"
                        ]
                    },
                    "relativePeakThreshold": {
                        "type": "FloatParam",
                        "value": 0.01
                    },
                    "gridFiltering": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "workingColorSpace": {
                        "type": "ChoiceParam",
                        "value": "sRGB",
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
                    "forceCpuExtraction": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "maxThreads": {
                        "type": "IntParam",
                        "value": 0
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
                    }
                }
            }
        },
        "FeatureMatching": {
            "2.2": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "featuresFolders": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "File",
                            "value": ""
                        }
                    },
                    "imagePairsList": {
                        "type": "File",
                        "value": ""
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
                    "photometricMatchingMethod": {
                        "type": "ChoiceParam",
                        "value": "ANN_L2",
                        "values": [
                            "BRUTE_FORCE_L2",
                            "ANN_L2",
                            "CASCADE_HASHING_L2",
                            "FAST_CASCADE_HASHING_L2",
                            "BRUTE_FORCE_HAMMING"
                        ]
                    },
                    "geometricEstimator": {
                        "type": "ChoiceParam",
                        "value": "acransac",
                        "values": [
                            "acransac",
                            "loransac"
                        ]
                    },
                    "geometricFilterType": {
                        "type": "ChoiceParam",
                        "value": "fundamental_matrix",
                        "values": [
                            "fundamental_matrix",
                            "fundamental_with_distortion",
                            "essential_matrix",
                            "homography_matrix",
                            "homography_growing",
                            "no_filtering"
                        ]
                    },
                    "distanceRatio": {
                        "type": "FloatParam",
                        "value": 0.8
                    },
                    "maxIteration": {
                        "type": "IntParam",
                        "value": 50000
                    },
                    "geometricError": {
                        "type": "FloatParam",
                        "value": 0.0
                    },
                    "knownPosesGeometricErrorMax": {
                        "type": "FloatParam",
                        "value": 5.0
                    },
                    "minRequired2DMotion": {
                        "type": "FloatParam",
                        "value": -1.0
                    },
                    "maxMatches": {
                        "type": "IntParam",
                        "value": 0
                    },
                    "savePutativeMatches": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "crossMatching": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "guidedMatching": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "matchFromKnownCameraPoses": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "exportDebugFiles": {
                        "type": "BoolParam",
                        "value": false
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
                        "value": "{nodeCacheFolder}"
                    }
                }
            }
        },
        "ImageMatching": {
            "2.1": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "featuresFolders": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "File",
                            "value": ""
                        }
                    },
                    "method": {
                        "type": "ChoiceParam",
                        "value": "SequentialAndVocabularyTree",
                        "values": [
                            "VocabularyTree",
                            "Sequential",
                            "SequentialAndVocabularyTree",
                            "Exhaustive",
                            "Frustum",
                            "FrustumOrVocabularyTree",
                            "Mirror"
                        ]
                    },
                    "tree": {
                        "type": "File",
                        "value": "${ALICEVISION_VOCTREE}"
                    },
                    "weights": {
                        "type": "File",
                        "value": ""
                    },
                    "minNbImages": {
                        "type": "IntParam",
                        "value": 200
                    },
                    "maxDescriptors": {
                        "type": "IntParam",
                        "value": 500
                    },
                    "nbMatches": {
                        "type": "IntParam",
                        "value": 40
                    },
                    "nbNeighbors": {
                        "type": "IntParam",
                        "value": 5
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
                        "value": "{nodeCacheFolder}/imageMatches.txt"
                    }
                }
            }
        },
        "IntrinsicsTransforming": {
            "1.1": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "inputTracks": {
                        "type": "File",
                        "value": ""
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
                    "fakeFov": {
                        "type": "FloatParam",
                        "value": 90.0
                    },
                    "scaleFactor": {
                        "type": "FloatParam",
                        "value": 1.0
                    },
                    "correctPrincipalPoint": {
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
                        "value": "{nodeCacheFolder}/sfmData.usda"
                    },
                    "outputTracks": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/tracksFile.json"
                    }
                }
            }
        },
        "MeshFiltering": {
            "3.0": {
                "inputs": {
                    "inputMesh": {
                        "type": "File",
                        "value": ""
                    },
                    "outputMeshFileType": {
                        "type": "ChoiceParam",
                        "value": "obj",
                        "values": [
                            "gltf",
                            "obj",
                            "fbx",
                            "stl"
                        ]
                    },
                    "keepLargestMeshOnly": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "smoothingSubset": {
                        "type": "ChoiceParam",
                        "value": "all",
                        "values": [
                            "all",
                            "surface_boundaries",
                            "surface_inner_part"
                        ]
                    },
                    "smoothingBoundariesNeighbours": {
                        "type": "IntParam",
                        "value": 0
                    },
                    "smoothingIterations": {
                        "type": "IntParam",
                        "value": 5
                    },
                    "smoothingLambda": {
                        "type": "FloatParam",
                        "value": 1.0
                    },
                    "filteringSubset": {
                        "type": "ChoiceParam",
                        "value": "all",
                        "values": [
                            "all",
                            "surface_boundaries",
                            "surface_inner_part"
                        ]
                    },
                    "filteringIterations": {
                        "type": "IntParam",
                        "value": 1
                    },
                    "filterLargeTrianglesFactor": {
                        "type": "FloatParam",
                        "value": 60.0
                    },
                    "filterTrianglesRatio": {
                        "type": "FloatParam",
                        "value": 0.0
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
                    "outputMesh": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
                    }
                }
            }
        },
        "Meshing": {
            "7.0": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "depthMapsFolder": {
                        "type": "File",
                        "value": ""
                    },
                    "outputMeshFileType": {
                        "type": "ChoiceParam",
                        "value": "obj",
                        "values": [
                            "gltf",
                            "obj",
                            "fbx",
                            "stl"
                        ]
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
                    "estimateSpaceFromSfM": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "estimateSpaceMinObservations": {
                        "type": "IntParam",
                        "value": 3
                    },
                    "estimateSpaceMinObservationAngle": {
                        "type": "FloatParam",
                        "value": 10.0
                    },
                    "maxInputPoints": {
                        "type": "IntParam",
                        "value": 50000000
                    },
                    "maxPoints": {
                        "type": "IntParam",
                        "value": 5000000
                    },
                    "maxPointsPerVoxel": {
                        "type": "IntParam",
                        "value": 1000000
                    },
                    "minStep": {
                        "type": "IntParam",
                        "value": 2
                    },
                    "partitioning": {
                        "type": "ChoiceParam",
                        "value": "singleBlock",
                        "values": [
                            "singleBlock",
                            "auto"
                        ]
                    },
                    "repartition": {
                        "type": "ChoiceParam",
                        "value": "multiResolution",
                        "values": [
                            "multiResolution",
                            "regularGrid"
                        ]
                    },
                    "angleFactor": {
                        "type": "FloatParam",
                        "value": 15.0
                    },
                    "simFactor": {
                        "type": "FloatParam",
                        "value": 15.0
                    },
                    "minVis": {
                        "type": "IntParam",
                        "value": 2
                    },
                    "pixSizeMarginInitCoef": {
                        "type": "FloatParam",
                        "value": 2.0
                    },
                    "pixSizeMarginFinalCoef": {
                        "type": "FloatParam",
                        "value": 4.0
                    },
                    "voteMarginFactor": {
                        "type": "FloatParam",
                        "value": 4.0
                    },
                    "contributeMarginFactor": {
                        "type": "FloatParam",
                        "value": 2.0
                    },
                    "simGaussianSizeInit": {
                        "type": "FloatParam",
                        "value": 10.0
                    },
                    "simGaussianSize": {
                        "type": "FloatParam",
                        "value": 10.0
                    },
                    "minAngleThreshold": {
                        "type": "FloatParam",
                        "value": 1.0
                    },
                    "refineFuse": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "helperPointsGridSize": {
                        "type": "IntParam",
                        "value": 10
                    },
                    "densify": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "densifyNbFront": {
                        "type": "IntParam",
                        "value": 1
                    },
                    "densifyNbBack": {
                        "type": "IntParam",
                        "value": 1
                    },
                    "densifyScale": {
                        "type": "FloatParam",
                        "value": 20.0
                    },
                    "nPixelSizeBehind": {
                        "type": "FloatParam",
                        "value": 4.0
                    },
                    "fullWeight": {
                        "type": "FloatParam",
                        "value": 1.0
                    },
                    "voteFilteringForWeaklySupportedSurfaces": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "addLandmarksToTheDensePointCloud": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "invertTetrahedronBasedOnNeighborsNbIterations": {
                        "type": "IntParam",
                        "value": 10
                    },
                    "minSolidAngleRatio": {
                        "type": "FloatParam",
                        "value": 0.2
                    },
                    "nbSolidAngleFilteringIterations": {
                        "type": "IntParam",
                        "value": 2
                    },
                    "colorizeOutput": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "addMaskHelperPoints": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "maskHelperPointsWeight": {
                        "type": "FloatParam",
                        "value": 1.0
                    },
                    "maskBorderSize": {
                        "type": "IntParam",
                        "value": 4
                    },
                    "maxNbConnectedHelperPoints": {
                        "type": "IntParam",
                        "value": 50
                    },
                    "saveRawDensePointCloud": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "exportDebugTetrahedralization": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "seed": {
                        "type": "IntParam",
                        "value": 0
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
                    "outputMesh": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
                    },
                    "output": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/densePointCloud.usda"
                    }
                }
            }
        },
        "RelativePoseEstimating": {
            "3.2": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "tracksFilename": {
                        "type": "File",
                        "value": ""
                    },
                    "enforcePureRotation": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "countIterations": {
                        "type": "IntParam",
                        "value": 1024
                    },
                    "minInliers": {
                        "type": "IntParam",
                        "value": 35
                    },
                    "distanceThreshold": {
                        "type": "FloatParam",
                        "value": 4.0
                    },
                    "imagePairsList": {
                        "type": "File",
                        "value": ""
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
                        "value": "{nodeCacheFolder}"
                    }
                }
            }
        },
        "SfMBootStrapping": {
            "4.3": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "method": {
                        "type": "ChoiceParam",
                        "value": "classic",
                        "values": [
                            "classic",
                            "mesh",
                            "mesh_single",
                            "depth"
                        ]
                    },
                    "tracksFilename": {
                        "type": "File",
                        "value": ""
                    },
                    "meshFilename": {
                        "type": "File",
                        "value": ""
                    },
                    "pairs": {
                        "type": "File",
                        "value": ""
                    },
                    "minAngleSoftInitialPair": {
                        "type": "FloatParam",
                        "value": 5.0
                    },
                    "minAngleHardInitialPair": {
                        "type": "FloatParam",
                        "value": 1.0
                    },
                    "maxAngleInitialPair": {
                        "type": "FloatParam",
                        "value": 40.0
                    },
                    "initialPairA": {
                        "type": "File",
                        "value": ""
                    },
                    "initialPairB": {
                        "type": "File",
                        "value": ""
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
                        "value": "{nodeCacheFolder}/bootstrap.usda"
                    },
                    "outputViewsAndPoses": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/cameras.sfm"
                    }
                }
            }
        },
        "SfMColorizing": {
            "1.0": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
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
                        "value": "{nodeCacheFolder}/sfmData.usda"
                    }
                }
            }
        },
        "SfMExpanding": {
            "2.8": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "tracksFilename": {
                        "type": "File",
                        "value": ""
                    },
                    "meshFilename": {
                        "type": "File",
                        "value": ""
                    },
                    "localizerEstimatorMaxIterations": {
                        "type": "IntParam",
                        "value": 50000
                    },
                    "localizerEstimatorError": {
                        "type": "FloatParam",
                        "value": 0.0
                    },
                    "enableDepthPrior": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "ignoreMultiviewOnPrior": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "lockScenePreviouslyReconstructed": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "useLocalBA": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "useTemporalConstraint": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "tscPositionWeight": {
                        "type": "FloatParam",
                        "value": 10.0
                    },
                    "tscOrientationWeight": {
                        "type": "FloatParam",
                        "value": 10.0
                    },
                    "tscC0positionWeight": {
                        "type": "FloatParam",
                        "value": 0.0
                    },
                    "tscC1positionWeight": {
                        "type": "FloatParam",
                        "value": 1.0
                    },
                    "tscC2positionWeight": {
                        "type": "FloatParam",
                        "value": 1.0
                    },
                    "tscC0orientationWeight": {
                        "type": "FloatParam",
                        "value": 0.0
                    },
                    "tscC1orientationWeight": {
                        "type": "FloatParam",
                        "value": 1.0
                    },
                    "tscC2orientationWeight": {
                        "type": "FloatParam",
                        "value": 1.0
                    },
                    "tscLand2ViewsRegWeight": {
                        "type": "FloatParam",
                        "value": 0.0
                    },
                    "tscTrajLengthRegWeight": {
                        "type": "FloatParam",
                        "value": 0.0
                    },
                    "localBAGraphDistance": {
                        "type": "IntParam",
                        "value": 1
                    },
                    "nbFirstUnstableCameras": {
                        "type": "IntParam",
                        "value": 30
                    },
                    "maxImagesPerGroup": {
                        "type": "IntParam",
                        "value": 30
                    },
                    "bundleAdjustmentMaxOutliers": {
                        "type": "IntParam",
                        "value": 50
                    },
                    "weakResectionSize": {
                        "type": "IntParam",
                        "value": 100
                    },
                    "minNumberOfObservationsForTriangulation": {
                        "type": "IntParam",
                        "value": 2
                    },
                    "minAngleForTriangulation": {
                        "type": "FloatParam",
                        "value": 3.0
                    },
                    "minAngleForLandmark": {
                        "type": "FloatParam",
                        "value": 2.0
                    },
                    "maxReprojectionError": {
                        "type": "FloatParam",
                        "value": 4.0
                    },
                    "maxTriangulationError": {
                        "type": "FloatParam",
                        "value": 8.0
                    },
                    "maxIterationCount": {
                        "type": "IntParam",
                        "value": 50
                    },
                    "lockAllIntrinsics": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "enableStructureRefinement": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "enableObservationsWeighting": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "lossParameter": {
                        "type": "FloatParam",
                        "value": 16.0
                    },
                    "minNbCamerasToRefinePrincipalPoint": {
                        "type": "IntParam",
                        "value": 3
                    },
                    "useRigConstraint": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "rigMinNbCamerasForCalibration": {
                        "type": "IntParam",
                        "value": 20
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
                        "value": "{nodeCacheFolder}/sfmExpanded.usda"
                    },
                    "outputViewsAndPoses": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/cameras.sfm"
                    }
                }
            }
        },
        "SfMTransform": {
            "3.3": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "method": {
                        "type": "ChoiceParam",
                        "value": "auto",
                        "values": [
                            "transformation",
                            "manual",
                            "auto",
                            "auto_from_cameras",
                            "auto_from_cameras_x_axis",
                            "auto_from_landmarks",
                            "from_single_camera",
                            "from_center_camera",
                            "from_markers",
                            "from_gps",
                            "from_lineup",
                            "align_ground",
                            "from_depthmaps"
                        ]
                    },
                    "lineUp": {
                        "type": "File",
                        "value": ""
                    },
                    "tracksFile": {
                        "type": "File",
                        "value": ""
                    },
                    "objectFile": {
                        "type": "File",
                        "value": ""
                    },
                    "transformation": {
                        "type": "StringParam",
                        "value": ""
                    },
                    "manualTransform": {
                        "type": "GroupAttribute",
                        "name": "manualTransform",
                        "items": {
                            "manualTranslation": {
                                "type": "GroupAttribute",
                                "name": "manualTranslation",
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
                            "manualRotation": {
                                "type": "GroupAttribute",
                                "name": "manualRotation",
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
                            "manualScale": {
                                "type": "FloatParam",
                                "value": 1.0
                            }
                        }
                    },
                    "landmarksDescriberTypes": {
                        "type": "ChoiceParam",
                        "value": [
                            "sift",
                            "dspsift",
                            "akaze"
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
                    "scale": {
                        "type": "FloatParam",
                        "value": 1.0
                    },
                    "markers": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "GroupAttribute",
                            "name": "markerAlign",
                            "items": {
                                "markerId": {
                                    "type": "IntParam",
                                    "value": 0
                                },
                                "markerCoord": {
                                    "type": "GroupAttribute",
                                    "name": "markerCoord",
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
                                }
                            }
                        }
                    },
                    "applyScale": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "applyRotation": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "applyTranslation": {
                        "type": "BoolParam",
                        "value": true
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
                        "value": "{nodeCacheFolder}/sfmExpanded.usda"
                    },
                    "outputViewsAndPoses": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/cameras.sfm"
                    }
                }
            }
        },
        "Texturing": {
            "6.0": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "imagesFolder": {
                        "type": "File",
                        "value": ""
                    },
                    "normalsFolder": {
                        "type": "File",
                        "value": ""
                    },
                    "inputMesh": {
                        "type": "File",
                        "value": ""
                    },
                    "inputRefMesh": {
                        "type": "File",
                        "value": ""
                    },
                    "textureSide": {
                        "type": "ChoiceParam",
                        "value": 8192,
                        "values": [
                            1024,
                            2048,
                            4096,
                            8192,
                            16384
                        ]
                    },
                    "downscale": {
                        "type": "ChoiceParam",
                        "value": 2,
                        "values": [
                            1,
                            2,
                            4,
                            8
                        ]
                    },
                    "outputMeshFileType": {
                        "type": "ChoiceParam",
                        "value": "obj",
                        "values": [
                            "obj",
                            "gltf",
                            "fbx",
                            "stl"
                        ]
                    },
                    "colorMapping": {
                        "type": "GroupAttribute",
                        "name": "colorMapping",
                        "items": {
                            "enable": {
                                "type": "BoolParam",
                                "value": true
                            },
                            "colorMappingFileType": {
                                "type": "ChoiceParam",
                                "value": "exr",
                                "values": [
                                    "exr",
                                    "png",
                                    "tiff",
                                    "jpg"
                                ]
                            }
                        }
                    },
                    "bumpMapping": {
                        "type": "GroupAttribute",
                        "name": "bumpMapping",
                        "items": {
                            "enable": {
                                "type": "BoolParam",
                                "value": true
                            },
                            "bumpType": {
                                "type": "ChoiceParam",
                                "value": "Normal",
                                "values": [
                                    "Height",
                                    "Normal"
                                ]
                            },
                            "normalFileType": {
                                "type": "ChoiceParam",
                                "value": "exr",
                                "values": [
                                    "exr",
                                    "png",
                                    "tiff",
                                    "jpg"
                                ]
                            },
                            "heightFileType": {
                                "type": "ChoiceParam",
                                "value": "exr",
                                "values": [
                                    "exr"
                                ]
                            }
                        }
                    },
                    "displacementMapping": {
                        "type": "GroupAttribute",
                        "name": "displacementMapping",
                        "items": {
                            "enable": {
                                "type": "BoolParam",
                                "value": true
                            },
                            "displacementMappingFileType": {
                                "type": "ChoiceParam",
                                "value": "exr",
                                "values": [
                                    "exr"
                                ]
                            }
                        }
                    },
                    "unwrapMethod": {
                        "type": "ChoiceParam",
                        "value": "Basic",
                        "values": [
                            "Basic",
                            "LSCM",
                            "ABF"
                        ]
                    },
                    "useUDIM": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "fillHoles": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "padding": {
                        "type": "IntParam",
                        "value": 5
                    },
                    "multiBandDownscale": {
                        "type": "IntParam",
                        "value": 4
                    },
                    "multiBandNbContrib": {
                        "type": "GroupAttribute",
                        "name": "multiBandNbContrib",
                        "items": {
                            "high": {
                                "type": "IntParam",
                                "value": 1
                            },
                            "midHigh": {
                                "type": "IntParam",
                                "value": 5
                            },
                            "midLow": {
                                "type": "IntParam",
                                "value": 10
                            },
                            "low": {
                                "type": "IntParam",
                                "value": 0
                            }
                        }
                    },
                    "useScore": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "bestScoreThreshold": {
                        "type": "FloatParam",
                        "value": 0.1
                    },
                    "angleHardThreshold": {
                        "type": "FloatParam",
                        "value": 90.0
                    },
                    "workingColorSpace": {
                        "type": "ChoiceParam",
                        "value": "sRGB",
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
                    "outputColorSpace": {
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
                    "correctEV": {
                        "type": "BoolParam",
                        "value": true
                    },
                    "forceVisibleByAllVertices": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "flipNormals": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "visibilityRemappingMethod": {
                        "type": "ChoiceParam",
                        "value": "PullPush",
                        "values": [
                            "Pull",
                            "Push",
                            "PullPush",
                            "MeshItself"
                        ]
                    },
                    "subdivisionTargetRatio": {
                        "type": "FloatParam",
                        "value": 0.8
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
                    "outputMesh": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/texturedMesh.{outputMeshFileTypeValue}"
                    },
                    "outputMaterial": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/texturedMesh.mtl"
                    },
                    "outputTextures": {
                        "type": "File",
                        "value": "{nodeCacheFolder}/texture_*.exr"
                    }
                }
            }
        },
        "TracksBuilding": {
            "1.0": {
                "inputs": {
                    "input": {
                        "type": "File",
                        "value": ""
                    },
                    "featuresFolders": {
                        "type": "ListAttribute",
                        "elementDesc": {
                            "type": "File",
                            "value": ""
                        }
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
                    "minInputTrackLength": {
                        "type": "IntParam",
                        "value": 2
                    },
                    "useOnlyMatchesFromInputFolder": {
                        "type": "BoolParam",
                        "value": false
                    },
                    "filterTrackForks": {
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
                        "value": "{nodeCacheFolder}/tracksFile.json"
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
                "size": 0,
                "split": 1
            },
            "uid": "62b201abc2a9780e3ed0d07e1c087195f4a962da",
            "inputs": {
                "viewpoints": [],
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
        "CameraInit_7": {
            "nodeType": "CameraInit",
            "version": "13.1",
            "position": [
                10.0,
                20.0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "62b201abc2a9780e3ed0d07e1c087195f4a962da",
            "inputs": {
                "viewpoints": [],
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
        "DepthMapFilter_1": {
            "nodeType": "DepthMapFilter",
            "version": "4.0",
            "position": [
                2605,
                -12
            ],
            "parallelization": {
                "blockSize": 24,
                "size": 0,
                "split": 0
            },
            "uid": "982917aad2510cfe16d95a03ec7bf54060910d62",
            "inputs": {
                "input": "{DepthMap_1.input}",
                "depthMapsFolder": "{DepthMap_1.output}",
                "minViewAngle": 2.0,
                "maxViewAngle": 70.0,
                "nNearestCams": 10,
                "minNumOfConsistentCams": 3,
                "minNumOfConsistentCamsWithLowSimilarity": 4,
                "pixToleranceFactor": 2.0,
                "pixSizeBall": 0,
                "pixSizeBallWithLowSimilarity": 0,
                "computeNormalMaps": false,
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
                "depth": "{nodeCacheFolder}/<VIEW_ID>_depthMap.exr",
                "sim": "{nodeCacheFolder}/<VIEW_ID>_simMap.exr",
                "normal": "{nodeCacheFolder}/<VIEW_ID>_normalMap.exr"
            }
        },
        "DepthMap_1": {
            "nodeType": "DepthMap",
            "version": "5.1",
            "position": [
                2405,
                -12
            ],
            "parallelization": {
                "blockSize": 12,
                "size": 0,
                "split": 0
            },
            "uid": "57e7a67be920820285028100352ce832f62768ff",
            "inputs": {
                "input": "{IntrinsicsTransforming_1.output}",
                "imagesFolder": "{ExportImages_1.output}",
                "downscale": 2,
                "minViewAngle": 2.0,
                "maxViewAngle": 70.0,
                "tiling": {
                    "tileBufferWidth": 1024,
                    "tileBufferHeight": 1024,
                    "tilePadding": 64,
                    "autoAdjustSmallImage": true
                },
                "chooseTCamsPerTile": true,
                "maxTCams": 10,
                "sgm": {
                    "sgmScale": 2,
                    "sgmStepXY": 2,
                    "sgmStepZ": -1,
                    "sgmMaxTCamsPerTile": 4,
                    "sgmWSH": 4,
                    "sgmUseSfmSeeds": true,
                    "sgmSeedsRangeInflate": 0.2,
                    "sgmDepthThicknessInflate": 0.0,
                    "sgmMaxSimilarity": 1.0,
                    "sgmGammaC": 5.5,
                    "sgmGammaP": 8.0,
                    "sgmP1": 10.0,
                    "sgmP2Weighting": 100.0,
                    "sgmMaxDepths": 1500,
                    "sgmDepthListPerTile": true,
                    "sgmUseConsistentScale": false
                },
                "refine": {
                    "refineEnabled": true,
                    "refineScale": 1,
                    "refineStepXY": 1,
                    "refineMaxTCamsPerTile": 4,
                    "refineSubsampling": 10,
                    "refineHalfNbDepths": 15,
                    "refineWSH": 3,
                    "refineSigma": 15.0,
                    "refineGammaC": 15.5,
                    "refineGammaP": 8.0,
                    "refineInterpolateMiddleDepth": false,
                    "refineUseConsistentScale": false
                },
                "colorOptimization": {
                    "colorOptimizationEnabled": true,
                    "colorOptimizationNbIterations": 100
                },
                "customPatchPattern": {
                    "sgmUseCustomPatchPattern": false,
                    "refineUseCustomPatchPattern": false,
                    "customPatchPatternSubparts": [],
                    "customPatchPatternGroupSubpartsPerLevel": false
                },
                "intermediateResults": {
                    "exportIntermediateDepthSimMaps": false,
                    "exportIntermediateNormalMaps": false,
                    "exportIntermediateVolumes": false,
                    "exportIntermediateCrossVolumes": false,
                    "exportIntermediateTopographicCutVolumes": false,
                    "exportIntermediateVolume9pCsv": false,
                    "exportTilePattern": false
                },
                "nbGPUs": 0,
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
                "depth": "{nodeCacheFolder}/<VIEW_ID>_depthMap.exr",
                "sim": "{nodeCacheFolder}/<VIEW_ID>_simMap.exr",
                "tilePattern": "{nodeCacheFolder}/<VIEW_ID>_tilePattern.obj",
                "depthSgm": "{nodeCacheFolder}/<VIEW_ID>_depthMap_sgm.exr",
                "depthSgmUpscaled": "{nodeCacheFolder}/<VIEW_ID>_depthMap_sgmUpscaled.exr",
                "depthRefined": "{nodeCacheFolder}/<VIEW_ID>_depthMap_refinedFused.exr"
            }
        },
        "ExportImages_1": {
            "nodeType": "ExportImages",
            "version": "1.1",
            "position": [
                2208.5,
                -10.0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "e9138b82a270fffd1322bd2e76e267ba55b2bcc4",
            "inputs": {
                "input": "{IntrinsicsTransforming_1.input}",
                "target": "{IntrinsicsTransforming_1.output}",
                "masksFolders": [],
                "outputFileType": "exr",
                "evCorrection": false,
                "exportFullROD": false,
                "namingMode": "viewid",
                "maskExtension": "exr",
                "storageDataType": "halfFinite",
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
                "undistorted": "{nodeCacheFolder}/<VIEW_ID>.{outputFileTypeValue}",
                "outputSfMData": "{nodeCacheFolder}/sfm.usda"
            }
        },
        "FeatureExtraction_1": {
            "nodeType": "FeatureExtraction",
            "version": "1.3",
            "position": [
                200,
                0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "8e108083e8ee142f00f91892ad873f1276f4299b",
            "inputs": {
                "input": "{CameraInit_1.output}",
                "masksFolder": "",
                "maskExtension": "png",
                "maskInvert": false,
                "describerTypes": [
                    "dspsift"
                ],
                "describerPreset": "normal",
                "maxNbFeatures": 0,
                "describerQuality": "normal",
                "contrastFiltering": "GridSort",
                "relativePeakThreshold": 0.01,
                "gridFiltering": true,
                "workingColorSpace": "sRGB",
                "forceCpuExtraction": true,
                "maxThreads": 0,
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
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureExtraction_2": {
            "nodeType": "FeatureExtraction",
            "version": "1.3",
            "position": [
                -1002.5,
                706.0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "bf0776bb9f8cd80064bcac5b133606aeba8f9ce9",
            "inputs": {
                "input": "",
                "masksFolder": "",
                "maskExtension": "png",
                "maskInvert": false,
                "describerTypes": [
                    "dspsift"
                ],
                "describerPreset": "normal",
                "maxNbFeatures": 0,
                "describerQuality": "normal",
                "contrastFiltering": "GridSort",
                "relativePeakThreshold": 0.01,
                "gridFiltering": true,
                "workingColorSpace": "sRGB",
                "forceCpuExtraction": true,
                "maxThreads": 0,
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
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureExtraction_3": {
            "nodeType": "FeatureExtraction",
            "version": "1.3",
            "position": [
                -1001.5,
                1206.0
            ],
            "parallelization": {
                "blockSize": 40,
                "size": 0,
                "split": 0
            },
            "uid": "bf0776bb9f8cd80064bcac5b133606aeba8f9ce9",
            "inputs": {
                "input": "",
                "masksFolder": "",
                "maskExtension": "png",
                "maskInvert": false,
                "describerTypes": [
                    "dspsift"
                ],
                "describerPreset": "normal",
                "maxNbFeatures": 0,
                "describerQuality": "normal",
                "contrastFiltering": "GridSort",
                "relativePeakThreshold": 0.01,
                "gridFiltering": true,
                "workingColorSpace": "sRGB",
                "forceCpuExtraction": true,
                "maxThreads": 0,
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
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureMatching_1": {
            "nodeType": "FeatureMatching",
            "version": "2.2",
            "position": [
                600,
                0
            ],
            "parallelization": {
                "blockSize": 20,
                "size": 0,
                "split": 0
            },
            "uid": "b63e18e7efab3cc1e4799abbe15e8288a638460c",
            "inputs": {
                "input": "{ImageMatching_1.input}",
                "featuresFolders": "{ImageMatching_1.featuresFolders}",
                "imagePairsList": "{ImageMatching_1.output}",
                "describerTypes": "{FeatureExtraction_1.describerTypes}",
                "photometricMatchingMethod": "ANN_L2",
                "geometricEstimator": "acransac",
                "geometricFilterType": "fundamental_matrix",
                "distanceRatio": 0.8,
                "maxIteration": 50000,
                "geometricError": 0.0,
                "knownPosesGeometricErrorMax": 5.0,
                "minRequired2DMotion": -1.0,
                "maxMatches": 0,
                "savePutativeMatches": false,
                "crossMatching": false,
                "guidedMatching": false,
                "matchFromKnownCameraPoses": false,
                "exportDebugFiles": false,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "Copied",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureMatching_2": {
            "nodeType": "FeatureMatching",
            "version": "2.2",
            "position": [
                -602.5,
                706.0
            ],
            "parallelization": {
                "blockSize": 20,
                "size": 0,
                "split": 0
            },
            "uid": "ff1ac55e53f7866dca059c6ca67cc464b0cd9652",
            "inputs": {
                "input": "",
                "featuresFolders": [],
                "imagePairsList": "",
                "describerTypes": "{FeatureExtraction_2.describerTypes}",
                "photometricMatchingMethod": "ANN_L2",
                "geometricEstimator": "acransac",
                "geometricFilterType": "fundamental_matrix",
                "distanceRatio": 0.8,
                "maxIteration": 50000,
                "geometricError": 0.0,
                "knownPosesGeometricErrorMax": 5.0,
                "minRequired2DMotion": -1.0,
                "maxMatches": 0,
                "savePutativeMatches": false,
                "crossMatching": false,
                "guidedMatching": false,
                "matchFromKnownCameraPoses": false,
                "exportDebugFiles": false,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "Copied",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "FeatureMatching_3": {
            "nodeType": "FeatureMatching",
            "version": "2.2",
            "position": [
                -601.5,
                1206.0
            ],
            "parallelization": {
                "blockSize": 20,
                "size": 0,
                "split": 0
            },
            "uid": "ff1ac55e53f7866dca059c6ca67cc464b0cd9652",
            "inputs": {
                "input": "",
                "featuresFolders": [],
                "imagePairsList": "",
                "describerTypes": "{FeatureExtraction_3.describerTypes}",
                "photometricMatchingMethod": "ANN_L2",
                "geometricEstimator": "acransac",
                "geometricFilterType": "fundamental_matrix",
                "distanceRatio": 0.8,
                "maxIteration": 50000,
                "geometricError": 0.0,
                "knownPosesGeometricErrorMax": 5.0,
                "minRequired2DMotion": -1.0,
                "maxMatches": 0,
                "savePutativeMatches": false,
                "crossMatching": false,
                "guidedMatching": false,
                "matchFromKnownCameraPoses": false,
                "exportDebugFiles": false,
                "randomSeed": 5489,
                "verboseLevel": "info"
            },
            "internalInputs": {
                "invalidation": "",
                "comment": "",
                "label": "Copied",
                "nodeDefaultLogLevel": "info",
                "color": ""
            },
            "outputs": {
                "output": "{nodeCacheFolder}"
            }
        },
        "ImageMatching_1": {
            "nodeType": "ImageMatching",
            "version": "2.1",
            "position": [
                400,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "833a698443d4555998cb7f519015313149603e56",
            "inputs": {
                "input": "{FeatureExtraction_1.input}",
                "featuresFolders": [
                    "{FeatureExtraction_1.output}"
                ],
                "method": "SequentialAndVocabularyTree",
                "tree": "${ALICEVISION_VOCTREE}",
                "weights": "",
                "minNbImages": 200,
                "maxDescriptors": 500,
                "nbMatches": 40,
                "nbNeighbors": 5,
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
                "output": "{nodeCacheFolder}/imageMatches.txt"
            }
        },
        "IntrinsicsTransforming_1": {
            "nodeType": "IntrinsicsTransforming",
            "version": "1.1",
            "position": [
                2007.5,
                -10.0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "88f411a4b4f360706834222db431276cf37af442",
            "inputs": {
                "input": "{SfMColorizing_2.output}",
                "inputTracks": "",
                "type": "pinhole",
                "fakeFov": 90.0,
                "scaleFactor": 1.0,
                "correctPrincipalPoint": false,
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
                "output": "{nodeCacheFolder}/sfmData.usda",
                "outputTracks": "{nodeCacheFolder}/tracksFile.json"
            }
        },
        "MeshFiltering_1": {
            "nodeType": "MeshFiltering",
            "version": "3.0",
            "position": [
                3005,
                -12
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "9e9bbffce0a4e2b604ed59a6d79c41e4a09e35fc",
            "inputs": {
                "inputMesh": "{Meshing_1.outputMesh}",
                "outputMeshFileType": "obj",
                "keepLargestMeshOnly": false,
                "smoothingSubset": "all",
                "smoothingBoundariesNeighbours": 0,
                "smoothingIterations": 5,
                "smoothingLambda": 1.0,
                "filteringSubset": "all",
                "filteringIterations": 1,
                "filterLargeTrianglesFactor": 60.0,
                "filterTrianglesRatio": 0.0,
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
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}"
            }
        },
        "Meshing_1": {
            "nodeType": "Meshing",
            "version": "7.0",
            "position": [
                2805,
                -12
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "5ce30e3ff93eae3a2d2433afa8549ddf21e7ab8b",
            "inputs": {
                "input": "{DepthMapFilter_1.input}",
                "depthMapsFolder": "{DepthMapFilter_1.output}",
                "outputMeshFileType": "obj",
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
                "estimateSpaceFromSfM": true,
                "estimateSpaceMinObservations": 3,
                "estimateSpaceMinObservationAngle": 10.0,
                "maxInputPoints": 50000000,
                "maxPoints": 5000000,
                "maxPointsPerVoxel": 1000000,
                "minStep": 2,
                "partitioning": "singleBlock",
                "repartition": "multiResolution",
                "angleFactor": 15.0,
                "simFactor": 15.0,
                "minVis": 2,
                "pixSizeMarginInitCoef": 2.0,
                "pixSizeMarginFinalCoef": 4.0,
                "voteMarginFactor": 4.0,
                "contributeMarginFactor": 2.0,
                "simGaussianSizeInit": 10.0,
                "simGaussianSize": 10.0,
                "minAngleThreshold": 1.0,
                "refineFuse": true,
                "helperPointsGridSize": 10,
                "densify": false,
                "densifyNbFront": 1,
                "densifyNbBack": 1,
                "densifyScale": 20.0,
                "nPixelSizeBehind": 4.0,
                "fullWeight": 1.0,
                "voteFilteringForWeaklySupportedSurfaces": true,
                "addLandmarksToTheDensePointCloud": false,
                "invertTetrahedronBasedOnNeighborsNbIterations": 10,
                "minSolidAngleRatio": 0.2,
                "nbSolidAngleFilteringIterations": 2,
                "colorizeOutput": false,
                "addMaskHelperPoints": false,
                "maskHelperPointsWeight": 1.0,
                "maskBorderSize": 4,
                "maxNbConnectedHelperPoints": 50,
                "saveRawDensePointCloud": false,
                "exportDebugTetrahedralization": false,
                "seed": 0,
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
                "outputMesh": "{nodeCacheFolder}/mesh.{outputMeshFileTypeValue}",
                "output": "{nodeCacheFolder}/densePointCloud.usda"
            }
        },
        "RelativePoseEstimating_1": {
            "nodeType": "RelativePoseEstimating",
            "version": "3.2",
            "position": [
                1000,
                0
            ],
            "parallelization": {
                "blockSize": 25,
                "size": 0,
                "split": 0
            },
            "uid": "d023b1c6db364ed055963c88c00ced6342609c2e",
            "inputs": {
                "input": "",
                "tracksFilename": "",
                "enforcePureRotation": false,
                "countIterations": 1024,
                "minInliers": 100,
                "distanceThreshold": 4.0,
                "imagePairsList": "{FeatureMatching_1.imagePairsList}",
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
                "output": "{nodeCacheFolder}"
            }
        },
        "SfMBootStrapping_1": {
            "nodeType": "SfMBootStrapping",
            "version": "4.3",
            "position": [
                1200,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "34c279c1f9e1f542034ed495a624317f08be1f0b",
            "inputs": {
                "input": "{RelativePoseEstimating_1.input}",
                "method": "classic",
                "tracksFilename": "{RelativePoseEstimating_1.tracksFilename}",
                "meshFilename": "",
                "pairs": "{RelativePoseEstimating_1.output}",
                "minAngleSoftInitialPair": 5.0,
                "minAngleHardInitialPair": 1.0,
                "maxAngleInitialPair": 40.0,
                "initialPairA": "",
                "initialPairB": "",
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
                "output": "{nodeCacheFolder}/bootstrap.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMColorizing_2": {
            "nodeType": "SfMColorizing",
            "version": "1.0",
            "position": [
                1800,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "756e693b9494fd0c1cec8de2e50d3df31191a1f8",
            "inputs": {
                "input": "{SfMTransform_1.output}",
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
                "output": "{nodeCacheFolder}/sfmData.usda"
            }
        },
        "SfMExpanding_1": {
            "nodeType": "SfMExpanding",
            "version": "2.8",
            "position": [
                1400,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "8e863b1e22fdb973cca89f8c0bbd61912b38d905",
            "inputs": {
                "input": "{SfMBootStrapping_1.output}",
                "tracksFilename": "{SfMBootStrapping_1.tracksFilename}",
                "meshFilename": "{SfMBootStrapping_1.meshFilename}",
                "localizerEstimatorMaxIterations": 50000,
                "localizerEstimatorError": 0.0,
                "enableDepthPrior": true,
                "ignoreMultiviewOnPrior": false,
                "lockScenePreviouslyReconstructed": false,
                "useLocalBA": true,
                "useTemporalConstraint": false,
                "tscPositionWeight": 10.0,
                "tscOrientationWeight": 10.0,
                "tscC0positionWeight": 0.0,
                "tscC1positionWeight": 1.0,
                "tscC2positionWeight": 1.0,
                "tscC0orientationWeight": 0.0,
                "tscC1orientationWeight": 1.0,
                "tscC2orientationWeight": 1.0,
                "tscLand2ViewsRegWeight": 0.0,
                "tscTrajLengthRegWeight": 0.0,
                "localBAGraphDistance": 1,
                "nbFirstUnstableCameras": 30,
                "maxImagesPerGroup": 30,
                "bundleAdjustmentMaxOutliers": 50,
                "weakResectionSize": 100,
                "minNumberOfObservationsForTriangulation": 2,
                "minAngleForTriangulation": 3.0,
                "minAngleForLandmark": 2.0,
                "maxReprojectionError": 4.0,
                "maxTriangulationError": 8.0,
                "maxIterationCount": 50,
                "lockAllIntrinsics": false,
                "enableStructureRefinement": true,
                "enableObservationsWeighting": false,
                "lossParameter": 16.0,
                "minNbCamerasToRefinePrincipalPoint": 3,
                "useRigConstraint": true,
                "rigMinNbCamerasForCalibration": 20,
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
                "output": "{nodeCacheFolder}/sfmExpanded.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "SfMTransform_1": {
            "nodeType": "SfMTransform",
            "version": "3.3",
            "position": [
                1600,
                0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "4dbab0cf729438b3264bd67c8eed79c78c50e445",
            "inputs": {
                "input": "{SfMExpanding_1.output}",
                "method": "auto",
                "lineUp": "",
                "tracksFile": "",
                "objectFile": "",
                "transformation": "",
                "manualTransform": {
                    "manualTranslation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "manualRotation": {
                        "x": 0.0,
                        "y": 0.0,
                        "z": 0.0
                    },
                    "manualScale": 1.0
                },
                "landmarksDescriberTypes": [
                    "sift",
                    "dspsift",
                    "akaze"
                ],
                "scale": 1.0,
                "markers": [],
                "applyScale": true,
                "applyRotation": true,
                "applyTranslation": true,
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
                "output": "{nodeCacheFolder}/sfmExpanded.usda",
                "outputViewsAndPoses": "{nodeCacheFolder}/cameras.sfm"
            }
        },
        "Texturing_1": {
            "nodeType": "Texturing",
            "version": "6.0",
            "position": [
                3205,
                -12
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "4b547f90da79b8f5564b120e52c7334c0544ee6f",
            "inputs": {
                "input": "{Meshing_1.output}",
                "imagesFolder": "{DepthMap_1.imagesFolder}",
                "normalsFolder": "",
                "inputMesh": "{MeshFiltering_1.outputMesh}",
                "inputRefMesh": "",
                "textureSide": 8192,
                "downscale": 2,
                "outputMeshFileType": "obj",
                "colorMapping": {
                    "enable": true,
                    "colorMappingFileType": "exr"
                },
                "bumpMapping": {
                    "enable": true,
                    "bumpType": "Normal",
                    "normalFileType": "exr",
                    "heightFileType": "exr"
                },
                "displacementMapping": {
                    "enable": true,
                    "displacementMappingFileType": "exr"
                },
                "unwrapMethod": "Basic",
                "useUDIM": true,
                "fillHoles": false,
                "padding": 5,
                "multiBandDownscale": 4,
                "multiBandNbContrib": {
                    "high": 1,
                    "midHigh": 5,
                    "midLow": 10,
                    "low": 0
                },
                "useScore": true,
                "bestScoreThreshold": 0.1,
                "angleHardThreshold": 90.0,
                "workingColorSpace": "sRGB",
                "outputColorSpace": "AUTO",
                "correctEV": true,
                "forceVisibleByAllVertices": false,
                "flipNormals": false,
                "visibilityRemappingMethod": "PullPush",
                "subdivisionTargetRatio": 0.8,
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
                "outputMesh": "{nodeCacheFolder}/texturedMesh.{outputMeshFileTypeValue}",
                "outputMaterial": "{nodeCacheFolder}/texturedMesh.mtl",
                "outputTextures": "{nodeCacheFolder}/texture_*.exr"
            }
        },
        "Texturing_2": {
            "nodeType": "Texturing",
            "version": "6.0",
            "position": [
                2002.5,
                694.0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a1974c3ac4795dbb385f2e763b7885515cb8aa27",
            "inputs": {
                "input": "",
                "imagesFolder": "",
                "normalsFolder": "",
                "inputMesh": "",
                "inputRefMesh": "",
                "textureSide": 8192,
                "downscale": 2,
                "outputMeshFileType": "obj",
                "colorMapping": {
                    "enable": true,
                    "colorMappingFileType": "exr"
                },
                "bumpMapping": {
                    "enable": true,
                    "bumpType": "Normal",
                    "normalFileType": "exr",
                    "heightFileType": "exr"
                },
                "displacementMapping": {
                    "enable": true,
                    "displacementMappingFileType": "exr"
                },
                "unwrapMethod": "Basic",
                "useUDIM": true,
                "fillHoles": false,
                "padding": 5,
                "multiBandDownscale": 4,
                "multiBandNbContrib": {
                    "high": 1,
                    "midHigh": 5,
                    "midLow": 10,
                    "low": 0
                },
                "useScore": true,
                "bestScoreThreshold": 0.1,
                "angleHardThreshold": 90.0,
                "workingColorSpace": "sRGB",
                "outputColorSpace": "AUTO",
                "correctEV": true,
                "forceVisibleByAllVertices": false,
                "flipNormals": false,
                "visibilityRemappingMethod": "PullPush",
                "subdivisionTargetRatio": 0.8,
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
                "outputMesh": "{nodeCacheFolder}/texturedMesh.{outputMeshFileTypeValue}",
                "outputMaterial": "{nodeCacheFolder}/texturedMesh.mtl",
                "outputTextures": "{nodeCacheFolder}/texture_*.exr"
            }
        },
        "Texturing_3": {
            "nodeType": "Texturing",
            "version": "6.0",
            "position": [
                2003.5,
                1194.0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "a1974c3ac4795dbb385f2e763b7885515cb8aa27",
            "inputs": {
                "input": "",
                "imagesFolder": "",
                "normalsFolder": "",
                "inputMesh": "",
                "inputRefMesh": "",
                "textureSide": 8192,
                "downscale": 2,
                "outputMeshFileType": "obj",
                "colorMapping": {
                    "enable": true,
                    "colorMappingFileType": "exr"
                },
                "bumpMapping": {
                    "enable": true,
                    "bumpType": "Normal",
                    "normalFileType": "exr",
                    "heightFileType": "exr"
                },
                "displacementMapping": {
                    "enable": true,
                    "displacementMappingFileType": "exr"
                },
                "unwrapMethod": "Basic",
                "useUDIM": true,
                "fillHoles": false,
                "padding": 5,
                "multiBandDownscale": 4,
                "multiBandNbContrib": {
                    "high": 1,
                    "midHigh": 5,
                    "midLow": 10,
                    "low": 0
                },
                "useScore": true,
                "bestScoreThreshold": 0.1,
                "angleHardThreshold": 90.0,
                "workingColorSpace": "sRGB",
                "outputColorSpace": "AUTO",
                "correctEV": true,
                "forceVisibleByAllVertices": false,
                "flipNormals": false,
                "visibilityRemappingMethod": "PullPush",
                "subdivisionTargetRatio": 0.8,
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
                "outputMesh": "{nodeCacheFolder}/texturedMesh.{outputMeshFileTypeValue}",
                "outputMaterial": "{nodeCacheFolder}/texturedMesh.mtl",
                "outputTextures": "{nodeCacheFolder}/texture_*.exr"
            }
        },
        "TracksBuilding_1": {
            "nodeType": "TracksBuilding",
            "version": "1.0",
            "position": [
                -401.5,
                1206.0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "323a131e413fe80421e1f41add589cfabf627335",
            "inputs": {
                "input": "{FeatureMatching_3.input}",
                "featuresFolders": "{FeatureMatching_3.featuresFolders}",
                "matchesFolders": [
                    "{FeatureMatching_3.output}"
                ],
                "describerTypes": "{FeatureMatching_3.describerTypes}",
                "minInputTrackLength": 2,
                "useOnlyMatchesFromInputFolder": false,
                "filterTrackForks": false,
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
                "output": "{nodeCacheFolder}/tracksFile.json"
            }
        },
        "TracksBuilding_2": {
            "nodeType": "TracksBuilding",
            "version": "1.0",
            "position": [
                -402.5,
                706.0
            ],
            "parallelization": {
                "blockSize": 0,
                "size": 0,
                "split": 1
            },
            "uid": "323a131e413fe80421e1f41add589cfabf627335",
            "inputs": {
                "input": "{FeatureMatching_2.input}",
                "featuresFolders": "{FeatureMatching_2.featuresFolders}",
                "matchesFolders": [
                    "{FeatureMatching_2.output}"
                ],
                "describerTypes": "{FeatureMatching_2.describerTypes}",
                "minInputTrackLength": 2,
                "useOnlyMatchesFromInputFolder": false,
                "filterTrackForks": false,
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
                "output": "{nodeCacheFolder}/tracksFile.json"
            }
        }
    }
}