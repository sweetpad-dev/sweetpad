//
//  MyBase+CoreDataProperties.swift
//  
//
//  Created by $(AUTHOR) on $(DATE).
//
//  This file was automatically generated and should not be edited.
//

public import Foundation
public import CoreData


public typealias MyBaseCoreDataPropertiesSet = NSSet

extension MyBase {

    @nonobjc public class func fetchRequest() -> NSFetchRequest<MyBase> {
        return NSFetchRequest<MyBase>(entityName: "Base")
    }

    @NSManaged nonisolated public var title: String?

}

extension MyBase : Identifiable {

}
